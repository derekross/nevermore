package app.nevermore

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import uniffi.nm_mobile.Target
import uniffi.nm_mobile.linkTarget

/**
 * Takes a `nostr:` or njump link tapped in another app and passes it to the
 * main screen, in Nevermore's own window rather than the other app's. It
 * shows nothing itself. A web link with nothing Nevermore can show goes on
 * to the browser.
 */
class LinkActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val link = intent?.data
        // Tapped again in the recent apps list: not a new request.
        val again = (intent?.flags ?: 0) and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (link != null && !again) runCatching { take(link) }
        finish()
    }

    private fun take(link: Uri) {
        val web = link.scheme.equals("https", true) || link.scheme.equals("http", true)
        if (web && linkTarget(link.toString()) is Target.Other) {
            // The browser by name of what it does, or the link would come back here.
            val browser = Intent(Intent.ACTION_VIEW, Uri.fromParts("https", "", null)).addCategory(Intent.CATEGORY_BROWSABLE)
            startActivity(Intent(Intent.ACTION_VIEW, link).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).apply { selector = browser })
            return
        }
        Engine.askedLink.value = link.toString()
        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP))
    }
}
