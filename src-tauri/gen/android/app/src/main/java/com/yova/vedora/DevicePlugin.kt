package com.yova.vedora

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import app.tauri.plugin.PluginManager
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.concurrent.Executors

@InvokeArg
class Address {
  lateinit var uri: String
}

@InvokeArg
class Look {
  lateinit var theme: String
}

/** What other apps have sent and the shell has not yet asked for. */
object Incoming {
  val uris = mutableListOf<Uri>()
  var text: String? = null

  fun receive(context: Context, intent: Intent?) {
    if (intent == null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
    val sent = when (intent.action) {
      Intent.ACTION_VIEW -> listOfNotNull(intent.data)
      Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE -> {
        val clip = intent.clipData
        val clipped = if (clip == null) emptyList() else (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
        clipped.ifEmpty { listOfNotNull(stream(intent)) }
      }
      else -> return
    }.filter { it.scheme == "content" }
    sent.forEach { keep(context, it) }
    uris.addAll(sent)
    if (sent.isEmpty()) text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
  }

  @Suppress("DEPRECATION")
  private fun stream(intent: Intent): Uri? = intent.getParcelableExtra(Intent.EXTRA_STREAM)
}

/** Asks to be let back in after a restart. Not every app that hands over a file allows it. */
private fun keep(context: Context, uri: Uri) {
  try {
    context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
  } catch (_: SecurityException) {
  }
}

/**
 * Files on Android, for `src/device.rs`. Vedora asks for no storage permission: the system's picker,
 * Share and Open with hand it one document or one folder at a time, each by its address.
 */
@TauriPlugin
class DevicePlugin(private val first: Activity) : Plugin(first) {
  // Android may close the screen and make another while the app, and this with it, lives on
  private val activity: Activity get() = PluginManager.activity ?: first

  // A file kept in the cloud is fetched as it is opened, which must not hold up the screen
  private val work = Executors.newCachedThreadPool()

  /* ------------------------------------------------------------ choosing */

  @Command
  fun pickFile(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
    startActivityForResult(invoke, intent, "picked")
  }

  @Command
  fun pickFolder(invoke: Invoke) {
    startActivityForResult(invoke, Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), "picked")
  }

  @ActivityCallback
  fun picked(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      invoke.resolve(JSObject())
      return
    }
    keep(activity, uri)
    work.execute {
      invoke.resolve(JSObject().apply {
        put("uri", uri.toString())
        put("name", nameOf(uri))
      })
    }
  }

  /* ------------------------------------------------------------ what other apps send */

  @Command
  fun incoming(invoke: Invoke) = activity.runOnUiThread {
    invoke.resolve(JSObject().apply {
      put("uris", JSArray(Incoming.uris.map(Uri::toString)))
      Incoming.text?.let { put("text", it) }
    })
    Incoming.uris.clear()
    Incoming.text = null
  }

  /* ------------------------------------------------------------ reading */

  /** Runs [read] off the main thread and answers with what it gives, or with what went wrong */
  private fun answer(invoke: Invoke, read: () -> JSObject) = work.execute {
    val got = try {
      read()
    } catch (e: Exception) {
      invoke.reject(e.message ?: e.javaClass.simpleName)
      return@execute
    }
    invoke.resolve(got)
  }

  @Command
  fun open(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(Address::class.java).uri)
    answer(invoke) {
      val file = seekable(
        activity.contentResolver.openFileDescriptor(uri, "r") ?: throw IllegalStateException("Nothing at this address")
      )
      JSObject().apply {
        put("name", nameOf(uri))
        activity.contentResolver.getType(uri)?.let { put("mime", it) }
        // Rust owns it from here, and closes it
        put("fd", file.detachFd())
      }
    }
  }

  /** Some apps pour a file down a pipe, which cannot be read out of order, so it is copied first */
  private fun seekable(from: ParcelFileDescriptor): ParcelFileDescriptor {
    try {
      Os.lseek(from.fileDescriptor, 0, OsConstants.SEEK_CUR)
      return from
    } catch (_: ErrnoException) {
    }
    val copy = File.createTempFile("piped", null, activity.cacheDir)
    try {
      ParcelFileDescriptor.AutoCloseInputStream(from).use { input -> copy.outputStream().use { input.copyTo(it) } }
      return ParcelFileDescriptor.open(copy, ParcelFileDescriptor.MODE_READ_ONLY)
    } finally {
      // An open file outlives its name, and leaves nothing behind once it is closed
      copy.delete()
    }
  }

  private fun nameOf(uri: Uri): String {
    val asked = if (DocumentsContract.isTreeUri(uri) && !DocumentsContract.isDocumentUri(activity, uri)) {
      DocumentsContract.buildDocumentUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri))
    } else {
      uri
    }
    val name = try {
      activity.contentResolver.query(asked, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
      }
    } catch (_: Exception) {
      null
    }
    return name?.ifBlank { null } ?: uri.lastPathSegment?.substringAfterLast('/') ?: "Document"
  }

  @Command
  fun list(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(Address::class.java).uri)
    answer(invoke) {
      val folder = if (DocumentsContract.isDocumentUri(activity, uri)) {
        DocumentsContract.getDocumentId(uri)
      } else {
        DocumentsContract.getTreeDocumentId(uri)
      }
      val items = JSArray()
      val columns = arrayOf(
        Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
        Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED
      )
      val children = DocumentsContract.buildChildDocumentsUriUsingTree(uri, folder)
      activity.contentResolver.query(children, columns, null, null, null)!!.use {
        while (it.moveToNext()) {
          val mime = it.getString(2)
          val isFolder = mime == Document.MIME_TYPE_DIR
          items.put(JSObject().apply {
            put("uri", DocumentsContract.buildDocumentUriUsingTree(uri, it.getString(0)).toString())
            put("name", it.getString(1) ?: "")
            if (!isFolder && mime != null) put("mime", mime)
            put("folder", isFolder)
            put("size", if (it.isNull(3)) 0 else maxOf(0, it.getLong(3)))
            put("modified", if (it.isNull(4)) 0 else maxOf(0, it.getLong(4)))
          })
        }
      }
      JSObject().apply { put("items", items) }
    }
  }

  /* ------------------------------------------------------------ handing on */

  private fun typeOf(uri: Uri) = activity.contentResolver.getType(uri) ?: "application/octet-stream"

  private fun choose(invoke: Invoke, intent: Intent) {
    intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    val chooser = Intent.createChooser(intent, null)
      .putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(ComponentName(activity, MainActivity::class.java)))
    try {
      activity.startActivity(chooser)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("No other app could take this file.")
    }
  }

  @Command
  fun openElsewhere(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(Address::class.java).uri)
    choose(invoke, Intent(Intent.ACTION_VIEW).setDataAndType(uri, typeOf(uri)))
  }

  @Command
  fun share(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(Address::class.java).uri)
    val intent = Intent(Intent.ACTION_SEND).setType(typeOf(uri)).putExtra(Intent.EXTRA_STREAM, uri)
    intent.clipData = android.content.ClipData.newRawUri(null, uri)
    choose(invoke, intent)
  }

  @Command
  fun print(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(Address::class.java).uri)
    val name = nameOf(uri)
    val printer = activity.getSystemService(Context.PRINT_SERVICE) as PrintManager
    printer.print(name, PdfPrint(uri, name), null)
    invoke.resolve()
  }

  /** Gives the printer the PDF as it is */
  private inner class PdfPrint(private val uri: Uri, private val name: String) : PrintDocumentAdapter() {
    override fun onLayout(
      old: PrintAttributes?, new: PrintAttributes?, cancel: CancellationSignal?, callback: LayoutResultCallback, extras: Bundle?
    ) {
      val info = PrintDocumentInfo.Builder(name).setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build()
      callback.onLayoutFinished(info, old != new)
    }

    override fun onWrite(
      pages: Array<out PageRange>?, to: ParcelFileDescriptor, cancel: CancellationSignal?, callback: WriteResultCallback
    ) = work.execute {
      try {
        activity.contentResolver.openFileDescriptor(uri, "r")!!.use { from ->
          FileInputStream(from.fileDescriptor).copyTo(FileOutputStream(to.fileDescriptor))
        }
        callback.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
      } catch (e: Exception) {
        callback.onWriteFailed(e.message)
      }
    }
  }

  /* ------------------------------------------------------------ theme */

  @Command
  fun dress(invoke: Invoke) {
    Theme.choose(activity, invoke.parseArgs(Look::class.java).theme)
    invoke.resolve()
  }
}
