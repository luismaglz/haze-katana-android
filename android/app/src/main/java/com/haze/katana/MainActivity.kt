package com.haze.katana

import android.Manifest
import android.app.NativeActivity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager

class MainActivity : NativeActivity() {
    companion object {
        private const val REQ_RECORD_AUDIO = 1001

        init {
            // NativeActivity dlopens libhaze.so without registering it with the app ClassLoader;
            // load it via the JVM so KatanaMidiBridge external JNI callbacks resolve.
            System.loadLibrary("haze")
        }

        @JvmStatic
        external fun nativeOnAudioPermissionGranted()
    }

    private lateinit var midiBridge: KatanaMidiBridge
    private lateinit var usbAudioBridge: KatanaUsbAudioBridge

    override fun onCreate(savedInstanceState: Bundle?) {
        // Initialize before super.onCreate() so libhaze.so's android_main can call JNI immediately.
        midiBridge = KatanaMidiBridge(this)
        usbAudioBridge = KatanaUsbAudioBridge(this)
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        applyImmersiveMode()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            applyImmersiveMode()
        }
    }

    override fun onDestroy() {
        usbAudioBridge.destroy()
        midiBridge.destroy()
        super.onDestroy()
    }

    private fun applyImmersiveMode() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.let { controller ->
                controller.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
                controller.systemBarsBehavior =
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = (
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    or View.SYSTEM_UI_FLAG_FULLSCREEN
                    or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    or View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                )
        }
    }

    // Called from Rust (crates/katana-midi/src/android.rs) via JNI
    fun openKatanaMidi(): String? = midiBridge.open()

    fun sendKatanaMidi(data: ByteArray): String? = midiBridge.send(data)

    fun closeKatanaMidi() = midiBridge.close()

    // Called from Rust (crates/haze-dsp/src/usb_audio.rs) via JNI
    fun detectKatanaUsbAudio(): String? = usbAudioBridge.detectDeviceLabel()

    fun openKatanaUsbAudio(): IntArray? = usbAudioBridge.open()

    fun getKatanaUsbRawDescriptors(): ByteArray? = usbAudioBridge.getRawDescriptors()

    fun closeKatanaUsbAudio() = usbAudioBridge.close()

    // Called from Rust (crates/katana-studio/src/android.rs) via JNI
    fun ensureRecordAudioPermission(): Boolean {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
            return true
        }
        runOnUiThread {
            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQ_RECORD_AUDIO)
        }
        return false
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_RECORD_AUDIO &&
            grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED
        ) {
            nativeOnAudioPermissionGranted()
        }
    }

    fun openUrl(url: String): Boolean = try {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        startActivity(intent)
        true
    } catch (_: Exception) {
        false
    }
}
