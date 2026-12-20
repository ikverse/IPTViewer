// Sign in's checks and Remove provider's second press, as the PC has them
// (pc/crates/ui/src/controller.rs: sign_in, "provdel"). The password is only looked at to
// see whether it is empty; it is never kept or shown here.
package app.iptviewer.state

import app.iptviewer.AppState
import app.iptviewer.nav.Route

enum class SignInField { NAME, ADDRESS, USERNAME, PASSWORD }

data class SignInProblem(val message: String, val field: SignInField)

object SignInCheck {
    const val NO_NAME = "Give this provider a name, for example Home."
    const val MISSING_NEW = "Enter the provider address, username and password."
    const val MISSING_EDIT = "Enter the provider address and username."
    const val BAD_ADDRESS = "The address should look like http://provider.example:8080"

    /** The first thing wrong with the form, and the field to put the cursor in; null: it can be sent. Editing: an empty password keeps the saved one. */
    fun check(name: String, address: String, username: String, passwordEmpty: Boolean, editing: Boolean): SignInProblem? {
        if (name.isBlank()) return SignInProblem(NO_NAME, SignInField.NAME)
        val missing = when {
            address.isBlank() -> SignInField.ADDRESS
            username.isBlank() -> SignInField.USERNAME
            !editing && passwordEmpty -> SignInField.PASSWORD
            else -> null
        }
        if (missing != null) return SignInProblem(if (editing) MISSING_EDIT else MISSING_NEW, missing)
        if (!addressLooksRight(address.trim())) return SignInProblem(BAD_ADDRESS, SignInField.ADDRESS)
        return null
    }

    /** http:// or https://, then no spaces, a dot, and not starting with a dot. */
    fun addressLooksRight(a: String): Boolean {
        val rest = when {
            a.startsWith("http://") -> a.removePrefix("http://")
            a.startsWith("https://") -> a.removePrefix("https://")
            else -> return false
        }
        return rest.none { it.isWhitespace() } && rest.contains('.') && !rest.startsWith('.')
    }
}

/** Remove provider: the first press turns the button into "Press again to remove", the second removes. */
object RemoveRule {
    const val ARMED = "Press again to remove"

    /** After a press on [id]'s Remove: what is armed now, and whether to remove [id]. */
    fun press(armed: String?, id: String): Pair<String?, Boolean> = if (armed == id) null to true else id to false
}

/** A failed first download goes back to Sign in for the provider it was for, with the message shown there. */
object SyncFailure {
    fun signInAgain(app: AppState, message: String): Route {
        app.signInError = message
        val id = app.services.openProvider.value?.id
        return Route.SignIn(editId = id, canGoBack = false, retry = id != null)
    }
}
