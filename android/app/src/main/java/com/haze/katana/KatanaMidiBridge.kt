package com.haze.katana

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbEndpoint
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import android.media.midi.MidiDevice
import android.media.midi.MidiDeviceInfo
import android.media.midi.MidiInputPort
import android.media.midi.MidiManager
import android.media.midi.MidiOutputPort
import android.media.midi.MidiReceiver
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import java.io.ByteArrayOutputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Bridges Android MIDI (`android.media.midi.MidiManager`) and direct USB Host bulk transfers
 * (`android.hardware.usb.UsbManager`, Roland/BOSS VID 0x0582 fallback) to `crates/katana-midi`.
 */
class KatanaMidiBridge(private val context: Context) {

    companion object {
        private const val TAG = "HazeMidi"
        private const val ROLAND_VENDOR_ID = 0x0582
        private const val ACTION_USB_PERMISSION = "com.haze.katana.USB_PERMISSION"

        @JvmStatic
        external fun nativeOnMidiReceived(data: ByteArray)

        @JvmStatic
        external fun nativeOnHotplug()
    }

    private val midiManager: MidiManager? =
        context.getSystemService(Context.MIDI_SERVICE) as? MidiManager
    private val usbManager: UsbManager? =
        context.getSystemService(Context.USB_SERVICE) as? UsbManager

    private val lock = Any()
    private val callbackThread = HandlerThread("haze-midi-cb").apply { start() }
    private val callbackHandler = Handler(callbackThread.looper)

    // Path 1: Android MidiManager state
    private var midiDevice: MidiDevice? = null
    private var midiInputPort: MidiInputPort? = null
    private var midiOutputPort: MidiOutputPort? = null

    // Path 2: Direct USB Host bulk transfer state (fallback when kernel lacks Roland USB quirk)
    private var usbConnection: UsbDeviceConnection? = null
    private var usbInterface: UsbInterface? = null
    private var usbOutEndpoint: UsbEndpoint? = null
    private var usbReaderThread: Thread? = null
    private var usbReading: AtomicBoolean? = null
    private val usbPermissionRequested = mutableSetOf<Int>()

    private val midiCallback = object : MidiManager.DeviceCallback() {
        override fun onDeviceAdded(device: MidiDeviceInfo) {
            Log.i(TAG, "MIDI device added: ${deviceLabel(device)}")
            safeNotifyHotplug()
        }

        override fun onDeviceRemoved(device: MidiDeviceInfo) {
            Log.i(TAG, "MIDI device removed: ${deviceLabel(device)}")
            safeNotifyHotplug()
        }
    }

    private val usbReceiver = object : BroadcastReceiver() {
        override fun onReceive(ctx: Context, intent: Intent) {
            val device: UsbDevice? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra(UsbManager.EXTRA_DEVICE)
            }
            when (intent.action) {
                UsbManager.ACTION_USB_DEVICE_ATTACHED,
                UsbManager.ACTION_USB_DEVICE_DETACHED -> {
                    synchronized(lock) {
                        if (device != null) {
                            usbPermissionRequested.remove(device.deviceId)
                        } else {
                            usbPermissionRequested.clear()
                        }
                    }
                    Log.i(TAG, "USB event: ${intent.action}")
                    safeNotifyHotplug()
                }
                ACTION_USB_PERMISSION -> {
                    val granted = intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)
                    if (granted) {
                        synchronized(lock) {
                            if (device != null) usbPermissionRequested.remove(device.deviceId)
                        }
                        Log.i(TAG, "USB permission granted")
                        safeNotifyHotplug()
                    } else {
                        Log.w(TAG, "USB permission denied; waiting for replug")
                    }
                }
            }
        }
    }

    init {
        midiManager?.registerDeviceCallback(midiCallback, callbackHandler)
        val filter = IntentFilter().apply {
            addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED)
            addAction(UsbManager.ACTION_USB_DEVICE_DETACHED)
            addAction(ACTION_USB_PERMISSION)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.registerReceiver(usbReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("DEPRECATION")
            context.registerReceiver(usbReceiver, filter)
        }
    }

    private fun safeNotifyHotplug() {
        try {
            nativeOnHotplug()
        } catch (t: UnsatisfiedLinkError) {
            Log.d(TAG, "native library not yet loaded for hotplug event")
        }
    }

    private fun safeDeliverMidi(msg: ByteArray) {
        try {
            nativeOnMidiReceived(msg)
        } catch (t: UnsatisfiedLinkError) {
            Log.d(TAG, "native library not yet loaded for MIDI delivery")
        }
    }

    fun open(): String? = synchronized(lock) {
        closeLocked()
        openViaMidiManager()?.let { return it }
        openViaUsbHost()?.let { return it }
        null
    }

    fun send(data: ByteArray): String? = synchronized(lock) {
        midiInputPort?.let { port ->
            return try {
                port.send(data, 0, data.size)
                null
            } catch (e: Exception) {
                "Android MIDI send failed: ${e.message}"
            }
        }
        val conn = usbConnection
        val epOut = usbOutEndpoint
        if (conn != null && epOut != null) {
            val packets = UsbMidiCodec.encode(data)
            if (packets.isEmpty()) return null
            val sent = conn.bulkTransfer(epOut, packets, packets.size, 500)
            return if (sent < 0) "USB bulkTransfer failed ($sent)" else null
        }
        "No open Katana MIDI connection"
    }

    fun close() = synchronized(lock) {
        closeLocked()
    }

    fun destroy() {
        try {
            context.unregisterReceiver(usbReceiver)
        } catch (_: Exception) {
        }
        midiManager?.unregisterDeviceCallback(midiCallback)
        close()
        callbackThread.quitSafely()
    }

    private fun closeLocked() {
        try {
            midiOutputPort?.close()
        } catch (_: Exception) {
        }
        try {
            midiInputPort?.close()
        } catch (_: Exception) {
        }
        try {
            midiDevice?.close()
        } catch (_: Exception) {
        }
        midiOutputPort = null
        midiInputPort = null
        midiDevice = null

        usbReading?.set(false)
        usbReading = null
        usbReaderThread?.interrupt()
        usbReaderThread = null
        try {
            usbInterface?.let { usbConnection?.releaseInterface(it) }
        } catch (_: Exception) {
        }
        try {
            usbConnection?.close()
        } catch (_: Exception) {
        }
        usbInterface = null
        usbOutEndpoint = null
        usbConnection = null
    }

    private fun openViaMidiManager(): String? {
        val mm = midiManager ?: return null
        val devices: Collection<MidiDeviceInfo> =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                mm.getDevicesForTransport(MidiManager.TRANSPORT_MIDI_BYTE_STREAM)
            } else {
                @Suppress("DEPRECATION")
                mm.devices.toList()
            }

        val candidates = devices
            .filter { it.inputPortCount > 0 && it.outputPortCount > 0 }
            .mapNotNull { info ->
                val prio = katanaDevicePriority(deviceLabel(info))
                if (prio < Int.MAX_VALUE) prio to info else null
            }
            .sortedBy { it.first }
            .map { it.second }

        for (info in candidates) {
            val label = deviceLabel(info)
            val latch = CountDownLatch(1)
            val opened = AtomicReference<MidiDevice?>(null)
            mm.openDevice(info, { dev ->
                opened.set(dev)
                latch.countDown()
            }, callbackHandler)

            if (!latch.await(3, TimeUnit.SECONDS)) {
                Log.w(TAG, "Timed out opening Android MIDI device: $label")
                continue
            }
            val dev = opened.get() ?: continue
            val inPort = dev.openInputPort(0)
            val outPort = dev.openOutputPort(0)
            if (inPort == null || outPort == null) {
                try { inPort?.close() } catch (_: Exception) {}
                try { outPort?.close() } catch (_: Exception) {}
                try { dev.close() } catch (_: Exception) {}
                Log.w(TAG, "Failed to open MIDI ports on $label")
                continue
            }

            val reassembler = SysExReassembler { msg -> safeDeliverMidi(msg) }
            outPort.connect(object : MidiReceiver() {
                override fun onSend(msg: ByteArray, offset: Int, count: Int, timestamp: Long) {
                    reassembler.feed(msg, offset, count)
                }
            })

            midiDevice = dev
            midiInputPort = inPort
            midiOutputPort = outPort
            Log.i(TAG, "Connected via Android MidiManager: $label")
            return label
        }
        return null
    }

    private fun openViaUsbHost(): String? {
        val um = usbManager ?: return null
        val candidates = um.deviceList.values
            .mapNotNull { dev ->
                val prio = katanaDevicePriority(dev.productName, dev.vendorId)
                if (prio < Int.MAX_VALUE) prio to dev else null
            }
            .sortedBy { it.first }
            .map { it.second }

        for (device in candidates) {
            if (!um.hasPermission(device)) {
                if (usbPermissionRequested.add(device.deviceId)) {
                    val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                        PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
                    } else {
                        PendingIntent.FLAG_UPDATE_CURRENT
                    }
                    val pi = PendingIntent.getBroadcast(
                        context,
                        0,
                        Intent(ACTION_USB_PERMISSION).setPackage(context.packageName),
                        flags,
                    )
                    um.requestPermission(device, pi)
                    Log.i(TAG, "Requested USB permission for ${device.productName ?: device.deviceName}")
                    return null
                }
                continue
            }

            val (iface, epIn, epOut) = findBulkMidiEndpoints(device) ?: continue
            val conn = um.openDevice(device) ?: continue
            if (!conn.claimInterface(iface, true)) {
                conn.close()
                Log.w(TAG, "Failed to claim USB interface ${iface.id}")
                continue
            }

            val reading = AtomicBoolean(true)
            usbConnection = conn
            usbInterface = iface
            usbOutEndpoint = epOut
            usbReading = reading

            val decoder = UsbMidiCodec.Decoder { msg -> safeDeliverMidi(msg) }
            val reader = Thread({
                val buf = ByteArray(maxOf(epIn.maxPacketSize, 64))
                while (reading.get() && !Thread.currentThread().isInterrupted) {
                    val n = conn.bulkTransfer(epIn, buf, buf.size, 250)
                    if (n > 0) {
                        decoder.feed(buf, n)
                    }
                }
            }, "haze-usb-midi-rx").apply {
                isDaemon = true
                start()
            }
            usbReaderThread = reader

            val label = device.productName?.takeIf { it.isNotBlank() } ?: "KATANA USB"
            Log.i(TAG, "Connected via Android UsbManager: $label")
            return "$label (USB)"
        }
        return null
    }

    private fun deviceLabel(info: MidiDeviceInfo): String {
        val props = info.properties
        val product = props.getString(MidiDeviceInfo.PROPERTY_PRODUCT)
        val name = props.getString(MidiDeviceInfo.PROPERTY_NAME)
        val mfg = props.getString(MidiDeviceInfo.PROPERTY_MANUFACTURER)
        return listOfNotNull(mfg, product ?: name)
            .filter { it.isNotBlank() }
            .distinct()
            .joinToString(" ")
            .ifBlank { "Android MIDI #${info.id}" }
    }

    private fun findBulkMidiEndpoints(
        device: UsbDevice,
    ): Triple<UsbInterface, UsbEndpoint, UsbEndpoint>? {
        var fallback: Triple<UsbInterface, UsbEndpoint, UsbEndpoint>? = null
        for (i in 0 until device.interfaceCount) {
            val iface = device.getInterface(i)
            var epIn: UsbEndpoint? = null
            var epOut: UsbEndpoint? = null
            for (e in 0 until iface.endpointCount) {
                val ep = iface.getEndpoint(e)
                if (ep.type != UsbConstants.USB_ENDPOINT_XFER_BULK) continue
                if (ep.direction == UsbConstants.USB_DIR_IN && epIn == null) epIn = ep
                if (ep.direction == UsbConstants.USB_DIR_OUT && epOut == null) epOut = ep
            }
            if (epIn != null && epOut != null) {
                val triple = Triple(iface, epIn, epOut)
                // Prefer standard Audio/MIDI Streaming subclass (3) if present.
                if (iface.interfaceClass == UsbConstants.USB_CLASS_AUDIO && iface.interfaceSubclass == 3) {
                    return triple
                }
                if (fallback == null) fallback = triple
            }
        }
        return fallback
    }
}

/**
 * Ranks MIDI/USB candidates so a Katana amp is always selected ahead of other BOSS/Roland gear.
 * Returns `Int.MAX_VALUE` for unrelated devices.
 */
internal fun katanaDevicePriority(name: String?, vendorId: Int? = null): Int {
    val upper = name?.uppercase() ?: ""
    return when {
        upper.contains("KATANA") -> 0
        upper.contains("BOSS") -> 1
        upper.contains("ROLAND") || vendorId == 0x0582 -> 2
        else -> Int.MAX_VALUE
    }
}

/**
 * Reassembles SysEx messages (`0xF0 .. 0xF7`) that Android `MidiReceiver.onSend` may split
 * across multiple callbacks.
 */
internal class SysExReassembler(private val onMessage: (ByteArray) -> Unit) {
    private val buf = ByteArrayOutputStream()
    private var inSysEx = false

    fun feed(data: ByteArray, offset: Int, count: Int) {
        val end = minOf(offset + count, data.size)
        var i = offset
        while (i < end) {
            val b = data[i].toInt() and 0xFF
            if (b == 0xF0) {
                buf.reset()
                buf.write(b)
                inSysEx = true
            } else if (inSysEx) {
                if (b >= 0xF8) {
                    // Real-time byte interleaved inside SysEx; ignore.
                } else {
                    buf.write(b)
                    if (b == 0xF7) {
                        inSysEx = false
                        onMessage(buf.toByteArray())
                        buf.reset()
                    } else if ((b and 0x80) != 0) {
                        // Unexpected status byte aborted SysEx.
                        inSysEx = false
                        buf.reset()
                    }
                }
            }
            i++
        }
    }
}

/**
 * Encodes and decodes standard 4-byte USB-MIDI Event Packets (USB MIDI 1.0 spec, Table 4-1).
 */
internal object UsbMidiCodec {
    fun encode(msg: ByteArray): ByteArray {
        if (msg.isEmpty()) return ByteArray(0)
        val out = ByteArrayOutputStream()
        if ((msg[0].toInt() and 0xFF) == 0xF0) {
            var i = 0
            while (i < msg.size) {
                val rem = msg.size - i
                when {
                    rem > 3 -> {
                        out.write(0x04) // SysEx starts or continues (3 bytes)
                        out.write(msg[i].toInt() and 0xFF)
                        out.write(msg[i + 1].toInt() and 0xFF)
                        out.write(msg[i + 2].toInt() and 0xFF)
                        i += 3
                    }
                    rem == 3 -> {
                        out.write(0x07) // SysEx ends with 3 bytes
                        out.write(msg[i].toInt() and 0xFF)
                        out.write(msg[i + 1].toInt() and 0xFF)
                        out.write(msg[i + 2].toInt() and 0xFF)
                        i += 3
                    }
                    rem == 2 -> {
                        out.write(0x06) // SysEx ends with 2 bytes
                        out.write(msg[i].toInt() and 0xFF)
                        out.write(msg[i + 1].toInt() and 0xFF)
                        out.write(0x00)
                        i += 2
                    }
                    else -> {
                        out.write(0x05) // SysEx ends with 1 byte
                        out.write(msg[i].toInt() and 0xFF)
                        out.write(0x00)
                        out.write(0x00)
                        i += 1
                    }
                }
            }
        }
        return out.toByteArray()
    }

    class Decoder(private val onMessage: (ByteArray) -> Unit) {
        private val reassembler = SysExReassembler(onMessage)

        fun feed(data: ByteArray, length: Int) {
            var i = 0
            while (i + 3 < length) {
                val cin = data[i].toInt() and 0x0F
                val payloadLen = when (cin) {
                    0x04, 0x07 -> 3
                    0x06 -> 2
                    0x05 -> 1
                    else -> 0
                }
                if (payloadLen > 0) {
                    reassembler.feed(data, i + 1, payloadLen)
                }
                i += 4
            }
        }
    }
}
