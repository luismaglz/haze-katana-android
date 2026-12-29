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
import android.os.Build
import android.util.Log

/**
 * Android USB Host audio bridge for BOSS Katana (and Roland USB Audio) interfaces.
 *
 * Android's stock USB audio driver often ignores vendor-specific Roland/BOSS audio interfaces
 * (class 0xFF). This bridge claims the Katana's isochronous OUT audio interface via UsbManager,
 * activates its streaming alternate setting, and hands the raw usbdevfs file descriptor and
 * USB descriptors to native Rust (`haze-dsp`), which streams PCM audio via USBDEVFS_SUBMITURB.
 */
class KatanaUsbAudioBridge(private val context: Context) {
    companion object {
        private const val TAG = "HazeUsbAudio"
        private const val ROLAND_VENDOR_ID = 0x0582
        private const val ACTION_USB_AUDIO_PERMISSION = "com.haze.katana.USB_AUDIO_PERMISSION"

        internal data class PlaybackTarget(
            val iface: UsbInterface,
            val idleIface: UsbInterface?,
            val epOut: UsbEndpoint,
        )

        internal fun rankAudioDevice(vendorId: Int, productName: String?): Int? {
            if (vendorId != ROLAND_VENDOR_ID) return null
            val name = productName?.uppercase().orEmpty()
            return when {
                name.contains("KATANA") -> 0
                name.contains("BOSS") -> 1
                else -> 2
            }
        }

        internal fun findPlaybackTarget(device: UsbDevice): PlaybackTarget? {
            val candidates = mutableListOf<Pair<UsbInterface, UsbEndpoint>>()
            for (i in 0 until device.interfaceCount) {
                val iface = device.getInterface(i)
                if (iface.alternateSetting <= 0) continue
                for (e in 0 until iface.endpointCount) {
                    val ep = iface.getEndpoint(e)
                    if (ep.type == UsbConstants.USB_ENDPOINT_XFER_ISOC &&
                        ep.direction == UsbConstants.USB_DIR_OUT
                    ) {
                        candidates.add(iface to ep)
                    }
                }
            }
            val (bestIface, bestEp) = candidates.minWithOrNull(
                compareBy<Pair<UsbInterface, UsbEndpoint>>(
                    { it.first.id },
                    { -it.second.maxPacketSize },
                    { it.first.alternateSetting },
                ),
            ) ?: return null

            var idle: UsbInterface? = null
            for (i in 0 until device.interfaceCount) {
                val iface = device.getInterface(i)
                if (iface.id == bestIface.id && iface.alternateSetting == 0) {
                    idle = iface
                    break
                }
            }
            return PlaybackTarget(bestIface, idle, bestEp)
        }
    }

    private val lock = Any()
    private val usbManager = context.getSystemService(Context.USB_SERVICE) as? UsbManager

    private var connection: UsbDeviceConnection? = null
    private var activeTarget: PlaybackTarget? = null
    private var rawDescriptors: ByteArray? = null

    private var permissionRequestedFor: String? = null
    private val deniedDevices = HashSet<String>()
    private var destroyed = false

    private val usbReceiver = object : BroadcastReceiver() {
        override fun onReceive(ctx: Context, intent: Intent) {
            when (intent.action) {
                ACTION_USB_AUDIO_PERMISSION -> {
                    val dev = getParcelableDevice(intent)
                    val granted = intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)
                    synchronized(lock) {
                        if (dev != null && permissionRequestedFor == dev.deviceName) {
                            permissionRequestedFor = null
                        }
                        if (dev != null) {
                            if (granted) {
                                deniedDevices.remove(dev.deviceName)
                            } else {
                                deniedDevices.add(dev.deviceName)
                            }
                        }
                    }
                }

                UsbManager.ACTION_USB_DEVICE_ATTACHED,
                UsbManager.ACTION_USB_DEVICE_DETACHED -> {
                    val dev = getParcelableDevice(intent)
                    synchronized(lock) {
                        if (dev != null) {
                            deniedDevices.remove(dev.deviceName)
                            if (permissionRequestedFor == dev.deviceName) {
                                permissionRequestedFor = null
                            }
                        }
                    }
                }
            }
        }
    }

    init {
        val filter = IntentFilter().apply {
            addAction(ACTION_USB_AUDIO_PERMISSION)
            addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED)
            addAction(UsbManager.ACTION_USB_DEVICE_DETACHED)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.registerReceiver(usbReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("DEPRECATION")
            context.registerReceiver(usbReceiver, filter)
        }
    }

    private fun getParcelableDevice(intent: Intent): UsbDevice? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE)
        }

    private fun findAudioDevice(): Pair<UsbDevice, PlaybackTarget>? {
        val mgr = usbManager ?: return null
        return mgr.deviceList.values
            .mapNotNull { dev ->
                val rank = rankAudioDevice(dev.vendorId, dev.productName) ?: return@mapNotNull null
                val target = findPlaybackTarget(dev) ?: return@mapNotNull null
                Triple(rank, dev, target)
            }
            .sortedBy { it.first }
            .firstOrNull()
            ?.let { (_, dev, target) -> dev to target }
    }

    /**
     * Returns a display label (e.g. "KATANA (USB Audio)") when a Roland/Katana USB device
     * with an isochronous OUT audio interface is attached, or null if none is present.
     */
    fun detectDeviceLabel(): String? {
        val (dev, _) = findAudioDevice() ?: return null
        val name = dev.productName?.trim().takeUnless { it.isNullOrEmpty() } ?: "KATANA"
        return "$name (USB Audio)"
    }

    /**
     * Opens the Katana USB audio interface, activates its streaming alternate setting, and
     * returns `[fd, interfaceId, altSetting, epOutAddress, maxPacketSize]`, or null on failure.
     */
    fun open(): IntArray? = synchronized(lock) {
        closeLocked()
        val mgr = usbManager ?: return null
        val (dev, target) = findAudioDevice() ?: return null

        if (!mgr.hasPermission(dev)) {
            if (!deniedDevices.contains(dev.deviceName) && permissionRequestedFor != dev.deviceName) {
                permissionRequestedFor = dev.deviceName
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                val pi = PendingIntent.getBroadcast(
                    context,
                    0,
                    Intent(ACTION_USB_AUDIO_PERMISSION).setPackage(context.packageName),
                    flags,
                )
                mgr.requestPermission(dev, pi)
            }
            Log.i(TAG, "Waiting for USB permission on ${dev.productName ?: dev.deviceName}")
            return null
        }

        val conn = mgr.openDevice(dev) ?: run {
            Log.w(TAG, "openDevice failed for ${dev.deviceName}")
            return null
        }

        if (!conn.claimInterface(target.iface, true)) {
            Log.w(TAG, "claimInterface(${target.iface.id}) failed")
            conn.close()
            return null
        }

        if (!conn.setInterface(target.iface)) {
            Log.w(
                TAG,
                "setInterface(id=${target.iface.id}, alt=${target.iface.alternateSetting}) failed",
            )
            conn.releaseInterface(target.iface)
            conn.close()
            return null
        }

        val fd = conn.fileDescriptor
        if (fd < 0) {
            conn.releaseInterface(target.iface)
            conn.close()
            return null
        }

        connection = conn
        activeTarget = target
        rawDescriptors = conn.rawDescriptors

        Log.i(
            TAG,
            "Opened USB audio: dev=${dev.productName} vid=0x${dev.vendorId.toString(16)} " +
                "pid=0x${dev.productId.toString(16)} iface=${target.iface.id} " +
                "alt=${target.iface.alternateSetting} ep=0x${target.epOut.address.toString(16)} " +
                "maxPkt=${target.epOut.maxPacketSize} fd=$fd",
        )

        intArrayOf(
            fd,
            target.iface.id,
            target.iface.alternateSetting,
            target.epOut.address,
            target.epOut.maxPacketSize,
        )
    }

    fun getRawDescriptors(): ByteArray? = synchronized(lock) { rawDescriptors?.copyOf() }

    fun close() = synchronized(lock) { closeLocked() }

    fun destroy() {
        synchronized(lock) {
            if (destroyed) return
            destroyed = true
            closeLocked()
        }
        try {
            context.unregisterReceiver(usbReceiver)
        } catch (_: IllegalArgumentException) {
        }
    }

    private fun closeLocked() {
        val conn = connection
        val target = activeTarget
        connection = null
        activeTarget = null
        rawDescriptors = null

        if (conn != null && target != null) {
            try {
                target.idleIface?.let { conn.setInterface(it) }
            } catch (_: Exception) {
            }
            try {
                conn.releaseInterface(target.iface)
            } catch (_: Exception) {
            }
        }
        try {
            conn?.close()
        } catch (_: Exception) {
        }
    }
}
