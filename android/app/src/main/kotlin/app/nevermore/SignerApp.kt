package app.nevermore

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import uniffi.nm_mobile.MobileException
import uniffi.nm_mobile.PhoneSigner
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * A signer app on this phone (NIP-55, e.g. Amber). Your key stays in that
 * app: Nevermore asks it to sign, encrypt and decrypt.
 *
 * What you told the signer to remember is answered in the background.
 * Anything else opens the signer so you can decide, which only works while
 * Nevermore is on screen.
 */
class SignerApp(private val context: Context) : PhoneSigner {
    private val saved = context.getSharedPreferences("signer-app", Context.MODE_PRIVATE)

    /** The signer app that answered the sign-in (its package name). */
    private var signerPackage: String?
        get() = saved.getString("package", null)
        set(value) {
            saved.edit().putString("package", value).apply()
        }

    // One question at a time: the signer app shows one screen.
    private val asking = ReentrantLock()

    @Volatile
    private var screen: Screen? = null

    /** The activity on screen, through which the signer app is opened. */
    class Screen(private val activity: ComponentActivity) {
        /** Android opens another app only from an app you can see. */
        val showing get() = activity.lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)

        @Volatile
        var waiting: CompletableFuture<ActivityResult>? = null
        val launcher = activity.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            waiting?.complete(result)
        }
    }

    /** Call in the activity's onCreate, before it starts. */
    fun attach(activity: ComponentActivity) {
        screen = Screen(activity)
    }

    fun detach() {
        screen = null
    }

    fun installed(): Boolean {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse("nostrsigner:"))
        return context.packageManager.queryIntentActivities(intent, 0).isNotEmpty()
    }

    /** The signer apps on this phone: package and name, for you to pick from. */
    fun apps(): List<Pair<String, String>> {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse("nostrsigner:"))
        val packages = context.packageManager
        return packages.queryIntentActivities(intent, 0)
            .mapNotNull { it.activityInfo }
            .distinctBy { it.packageName }
            .map { it.packageName to it.loadLabel(packages).toString() }
    }

    private fun fail(why: String): Nothing = throw MobileException.Failed(why)

    /** Open the signer app and wait for its answer. */
    private fun open(intent: Intent): Intent {
        val screen = screen ?: fail("Open Nevermore to approve this in your signer app")
        val answer = CompletableFuture<ActivityResult>()
        screen.waiting = answer
        try {
            screen.launcher.launch(intent)
        } catch (e: Exception) {
            fail("Couldn't open the signer app")
        }
        val result = try {
            answer.get(3, TimeUnit.MINUTES)
        } catch (e: Exception) {
            fail("The signer app didn't answer in time")
        } finally {
            screen.waiting = null
        }
        if (result.resultCode != Activity.RESULT_OK) fail("The signer app closed without answering")
        val data = result.data ?: fail("The signer app gave no answer")
        if (data.getBooleanExtra("rejected", false)) fail("You declined this in the signer app")
        return data
    }

    /**
     * Ask who you are. Opens the signer app, which also learns which
     * requests you'd like it to answer without asking each time.
     */
    fun askForAccount(which: String): String = asking.withLock {
        // Asked of one app, by name, and that is the app remembered. Leaving
        // it to Android (any app can say it handles "nostrsigner:") and then
        // believing whatever package name came back let another app put
        // itself in the middle, seeing what's sent to be encrypted.
        val chosen = which.takeIf { app -> apps().any { it.first == app } } ?: fail("That signer app isn't installed")
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse("nostrsigner:")).apply {
            `package` = chosen
            putExtra("type", "get_public_key")
            putExtra("permissions", PERMISSIONS)
        }
        val data = open(intent)
        val account = data.getStringExtra("result") ?: fail("The signer app didn't give a public key")
        val said = data.getStringExtra("package")
        if (said != null && said != chosen) fail("The signer app answered as a different app. Sign-in stopped.")
        signerPackage = chosen
        account
    }

    /** One request: in the background if you let the signer remember it, else by opening it. */
    private fun ask(type: String, payload: String, account: String, other: String = ""): Pair<String, String?> = asking.withLock {
        val signer = signerPackage ?: fail("No signer app is connected")
        val uri = Uri.parse("content://$signer.${type.uppercase()}")
        val cursor = try {
            context.contentResolver.query(uri, arrayOf(payload, other, account), null, null, null)
        } catch (e: Exception) {
            null
        }
        cursor?.use {
            // "Always reject": don't ask again by opening the signer.
            if (it.getColumnIndex("rejected") > -1) fail("Your signer app is set to decline this")
            if (it.moveToFirst()) {
                val result = it.getColumnIndex("result").takeIf { i -> i > -1 }?.let { i -> it.getString(i) }
                val event = it.getColumnIndex("event").takeIf { i -> i > -1 }?.let { i -> it.getString(i) }
                if (result != null || event != null) return@withLock (result ?: "") to event
            }
        }
        // A message that arrives while you're elsewhere waits until you're
        // back, rather than holding up everything for minutes.
        if (type.endsWith("decrypt") && screen?.showing != true) fail("Open Nevermore to read this with your signer app")
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse("nostrsigner:$payload")).apply {
            `package` = signer
            putExtra("type", type)
            putExtra("current_user", account)
            if (other.isNotEmpty()) putExtra("pubkey", other)
        }
        val data = open(intent)
        (data.getStringExtra("result") ?: "") to data.getStringExtra("event")
    }

    private fun text(answer: Pair<String, String?>): String =
        answer.first.ifEmpty { fail("The signer app gave an empty answer") }

    override fun signEvent(account: String, unsigned: String): String {
        val (signature, event) = ask("sign_event", unsigned, account)
        // The whole event if the signer gave it, else the signature: the
        // core checks either against what it asked for.
        return event?.takeIf { it.isNotEmpty() } ?: signature.ifEmpty { fail("The signer app gave an empty answer") }
    }

    override fun nip44Encrypt(account: String, to: String, plaintext: String): String =
        text(ask("nip44_encrypt", plaintext, account, to))

    override fun nip44Decrypt(account: String, from: String, payload: String): String =
        text(ask("nip44_decrypt", payload, account, from))

    override fun nip04Decrypt(account: String, from: String, payload: String): String =
        text(ask("nip04_decrypt", payload, account, from))

    private companion object {
        // What Nevermore does day to day, so the signer can offer to
        // remember them: notes, reposts, likes, comments, follows,
        // deletions, relay sign-in, and reading and writing private data.
        const val PERMISSIONS =
            """[{"type":"sign_event","kind":1},{"type":"sign_event","kind":6},{"type":"sign_event","kind":7},""" +
                """{"type":"sign_event","kind":1111},{"type":"sign_event","kind":3},{"type":"sign_event","kind":5},""" +
                """{"type":"sign_event","kind":22242},{"type":"nip44_encrypt"},{"type":"nip44_decrypt"},{"type":"nip04_decrypt"}]"""
    }
}
