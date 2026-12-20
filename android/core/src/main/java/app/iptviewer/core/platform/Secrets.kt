// Hides logins in a text, as the TV does (samsung/platform/common/errors.ts): the user and
// password parts of Xtream addresses, and every word given to Network.hideInErrors.
package app.iptviewer.core.platform

import java.util.concurrent.CopyOnWriteArrayList

class Secrets {
    private val words = CopyOnWriteArrayList<String>()

    /** Words to hide from now on; empty ones are ignored. */
    fun add(secrets: List<String>) {
        for (s in secrets) if (s.isNotEmpty() && s !in words) words += s
    }

    fun hide(text: String): String {
        var out = hideAddresses(text)
        // longest first, so a password that contains the user name is hidden whole
        for (s in words.sortedByDescending { it.length }) out = out.replace(s, "***")
        return out
    }

    companion object {
        private val QUERY = Regex("""([?&](?:username|password)=)[^&#\s"']*""", RegexOption.IGNORE_CASE)
        private val PATH = Regex("""(/(?:live|movie|series|timeshift)/)[^/\s"']+/[^/\s"']+/""", RegexOption.IGNORE_CASE)

        /** The login parts of any Xtream address in [text]: `?username=…&password=…` and `/live/user/pass/…`. */
        fun hideAddresses(text: String): String = text.replace(QUERY, "$1***").replace(PATH, "$1***/***/")
    }
}
