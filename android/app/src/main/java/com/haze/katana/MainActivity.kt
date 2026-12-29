package com.haze.katana

import android.Manifest
import android.app.Activity
import android.app.NativeActivity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import androidx.core.content.FileProvider
import java.io.File
import java.util.concurrent.Executors

internal object AndroidFileUtils {
    fun sanitizeFileName(raw: String?): String {
        val base = raw?.substringAfterLast('/')?.substringAfterLast('\\')?.trim().orEmpty()
        val cleaned = base.replace(Regex("[^A-Za-z0-9._ -]"), "_")
        return if (cleaned.isEmpty() || cleaned == "." || cleaned == "..") "import.tsl" else cleaned
    }

    fun mimeTypeForFile(name: String): String = when (name.substringAfterLast('.', "").lowercase()) {
        "wav" -> "audio/wav"
        "tsl", "haze", "nam", "json" -> "application/json"
        else -> "application/octet-stream"
    }

    fun commonMimeType(names: List<String>): String =
        names.map(::mimeTypeForFile).distinct().singleOrNull() ?: "*/*"
}

class MainActivity : NativeActivity() {
    companion object {
        private const val REQ_RECORD_AUDIO = 1001
        private const val REQ_OPEN_DOCUMENT = 1002
        private const val MAX_IMPORT_BYTES = 128L * 1024L * 1024L

        init {
            // NativeActivity dlopens libhaze.so without registering it with the app ClassLoader;
            // load it via the JVM so external JNI callbacks resolve.
            System.loadLibrary("haze")
        }

        @JvmStatic
        external fun nativeOnAudioPermissionGranted()

        @JvmStatic
        external fun nativeOnFilePicked(kind: String, path: String)
    }

    private lateinit var midiBridge: KatanaMidiBridge
    private val ioExecutor = Executors.newSingleThreadExecutor()

    @Volatile
    private var pendingImportKind: String = "preset"

    override fun onCreate(savedInstanceState: Bundle?) {
        // Initialize before super.onCreate() so libhaze.so's android_main can call JNI immediately.
        midiBridge = KatanaMidiBridge(this)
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
        ioExecutor.shutdownNow()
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

    fun pickFileForImport(kind: String): Boolean = try {
        pendingImportKind = kind
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        runOnUiThread {
            try {
                @Suppress("DEPRECATION")
                startActivityForResult(intent, REQ_OPEN_DOCUMENT)
            } catch (_: Exception) {
            }
        }
        true
    } catch (_: Exception) {
        false
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQ_OPEN_DOCUMENT || resultCode != Activity.RESULT_OK) {
            return
        }
        val uri = data?.data ?: return
        val kind = pendingImportKind
        ioExecutor.execute {
            copyPickedUriToCache(uri)?.let { file ->
                nativeOnFilePicked(kind, file.absolutePath)
            }
        }
    }

    private fun copyPickedUriToCache(uri: Uri): File? {
        return try {
            val displayName = queryDisplayName(uri)
            val safeName = AndroidFileUtils.sanitizeFileName(displayName)
            val importDir = File(File(cacheDir, "import"), System.nanoTime().toString()).apply { mkdirs() }
            val dest = File(importDir, safeName)
            contentResolver.openInputStream(uri)?.use { input ->
                dest.outputStream().use { output ->
                    val buf = ByteArray(16 * 1024)
                    var total = 0L
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > MAX_IMPORT_BYTES) {
                            dest.delete()
                            return null
                        }
                        output.write(buf, 0, n)
                    }
                }
            } ?: return null
            dest
        } catch (_: Exception) {
            null
        }
    }

    private fun queryDisplayName(uri: Uri): String? {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            val col = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (col >= 0 && c.moveToFirst()) {
                return c.getString(col)
            }
        }
        return uri.lastPathSegment
    }

    fun shareFiles(paths: Array<String>): Boolean = try {
        val files = paths.map { File(it) }.filter { it.isFile }
        if (files.isEmpty()) {
            false
        } else if (files.size == 1) {
            val file = files[0]
            val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
            val send = Intent(Intent.ACTION_SEND).apply {
                type = AndroidFileUtils.mimeTypeForFile(file.name)
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = Intent.createChooser(send, "Share ${file.name}")
            runOnUiThread {
                try {
                    startActivity(chooser)
                } catch (_: Exception) {
                }
            }
            true
        } else {
            val uris = ArrayList<Uri>(files.size)
            for (file in files) {
                uris.add(FileProvider.getUriForFile(this, "$packageName.fileprovider", file))
            }
            val send = Intent(Intent.ACTION_SEND_MULTIPLE).apply {
                type = AndroidFileUtils.commonMimeType(files.map { it.name })
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = Intent.createChooser(send, "Share ${files.size} exported files")
            runOnUiThread {
                try {
                    startActivity(chooser)
                } catch (_: Exception) {
                }
            }
            true
        }
    } catch (_: Exception) {
        false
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
