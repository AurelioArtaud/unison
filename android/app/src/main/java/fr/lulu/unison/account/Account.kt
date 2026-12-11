package fr.lulu.unison.account

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.File
import java.io.IOException
import java.net.URLEncoder

/** Le serveur des comptes. La clé « publishable » est faite pour être distribuée : ce sont les règles de la base qui protègent les données. */
object Backend {
    const val URL = "https://oyoweptpwkgniigkcdbh.supabase.co"
    const val KEY = "sb_publishable_u46OHm0s-qYBXXLep1ih-g_TJ1EPFyc"
    /** Page the confirmation email lands on; it hands the session back to the app (App Link or unison://auth). */
    const val EMAIL_REDIRECT = "https://unison.lthb.fr/auth/confirm/"
}

@Serializable
data class AccountSession(
    val userId: String,
    val email: String,
    val accessToken: String,
    val refreshToken: String,
    /** Fin de validité du jeton d'accès, en millisecondes. */
    val expiresAt: Long,
)

sealed interface AccountResult {
    data object SignedIn : AccountResult
    /** Compte créé : il faut cliquer sur le lien reçu par e-mail avant de se connecter. */
    data object ConfirmEmail : AccountResult
    data class Failed(val message: String) : AccountResult
}

/**
 * Compte Unison (e-mail et mot de passe, via Supabase Auth). Le mot de passe n'est jamais gardé : seuls les jetons
 * le sont, dans un fichier exclu des sauvegardes.
 */
class Account(
    private val file: File,
    private val http: OkHttpClient,
    private val baseUrl: String = Backend.URL,
    private val key: String = Backend.KEY,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val _session = MutableStateFlow(runCatching { json.decodeFromString<AccountSession>(file.readText()) }.getOrNull())
    val session: StateFlow<AccountSession?> = _session.asStateFlow()
    private val lock = Mutex()
    private val pendingFile = File(file.parentFile, "${file.name}.pending")

    suspend fun signIn(email: String, password: String): AccountResult =
        authenticate("token?grant_type=password", email, password)

    suspend fun signUp(email: String, password: String): AccountResult {
        val result = authenticate("signup?redirect_to=${URLEncoder.encode(Backend.EMAIL_REDIRECT, "UTF-8")}", email, password)
        // Remember who signed up here: only that address may complete sign-in from an email link.
        if (result == AccountResult.ConfirmEmail) runCatching { pendingFile.writeText(email.trim().lowercase()) }
        return result
    }

    /**
     * Completes sign-in from the confirmation link (https://unison.lthb.fr/auth/confirm#… opened as an App Link,
     * or unison://auth/callback?… handed over by that page). The tokens are checked with the server, and the
     * account must be the one created on this phone, so a crafted link cannot sign the phone into someone else's account.
     */
    suspend fun completeEmailLink(link: String): AccountResult = lock.withLock {
        val params = EmailLink.params(link) ?: return@withLock AccountResult.Failed("Lien de confirmation illisible")
        params["error_code"]?.let { code ->
            return@withLock AccountResult.Failed(
                if (code == "otp_expired") "Ce lien a expiré ou a déjà servi. Connecte-toi avec ton e-mail et ton mot de passe."
                else "La confirmation a échoué (${params["error_description"] ?: code})"
            )
        }
        val access = params["access_token"] ?: return@withLock AccountResult.Failed("Lien de confirmation incomplet")
        val refresh = params["refresh_token"] ?: return@withLock AccountResult.Failed("Lien de confirmation incomplet")
        val pending = runCatching { pendingFile.readText().trim() }.getOrNull()
        try {
            val (code, user) = get("user", access)
            if (code == 401 || code == 403) return@withLock AccountResult.Failed("Ce lien a expiré. Connecte-toi avec ton e-mail et ton mot de passe.")
            if (code !in 200..299) return@withLock AccountResult.Failed(explain(code, user))
            val id = user.string("id") ?: return@withLock AccountResult.Failed("Réponse du serveur inattendue")
            val email = user.string("email").orEmpty()
            if (pending == null || !email.equals(pending, ignoreCase = true)) {
                return@withLock AccountResult.Failed("Ce lien ne correspond pas au compte créé sur ce téléphone. Connecte-toi avec ton e-mail et ton mot de passe.")
            }
            val seconds = params["expires_in"]?.toLongOrNull() ?: 3600
            save(AccountSession(id, email, access, refresh, now() + seconds * 1000))
            runCatching { pendingFile.delete() }
            AccountResult.SignedIn
        } catch (e: IOException) {
            AccountResult.Failed("Serveur injoignable. Vérifie ta connexion.")
        }
    }

    private suspend fun authenticate(path: String, email: String, password: String): AccountResult = lock.withLock {
        try {
            val (code, body) = post(path, buildJsonObject { put("email", email.trim()); put("password", password) })
            if (code !in 200..299) return@withLock AccountResult.Failed(explain(code, body))
            val session = body.toSession() ?: return@withLock AccountResult.ConfirmEmail
            save(session)
            AccountResult.SignedIn
        } catch (e: IOException) {
            AccountResult.Failed("Serveur injoignable. Vérifie ta connexion.")
        }
    }

    /**
     * Un jeton d'accès valide pour parler à la base, renouvelé s'il expire bientôt. Null si l'on n'est pas connecté,
     * ou si le renouvellement est impossible pour l'instant.
     */
    suspend fun accessToken(): String? = lock.withLock {
        val current = _session.value ?: return@withLock null
        if (current.expiresAt - now() > REFRESH_MARGIN_MS) return@withLock current.accessToken
        try {
            val (code, body) = post("token?grant_type=refresh_token", buildJsonObject { put("refresh_token", current.refreshToken) })
            val renewed = if (code in 200..299) body.toSession() else null
            when {
                renewed != null -> { save(renewed); renewed.accessToken }
                // Jeton refusé (compte supprimé, session révoquée) : il faudra se reconnecter.
                code == 400 || code == 401 || code == 403 -> { save(null); null }
                else -> null
            }
        } catch (e: IOException) {
            null
        }
    }

    /** Déconnecte ce téléphone. La session est oubliée ici même si le serveur est injoignable. */
    suspend fun signOut() = lock.withLock {
        val current = _session.value ?: return@withLock
        save(null)
        try {
            post("logout?scope=local", buildJsonObject {}, current.accessToken)
        } catch (e: IOException) {
            // Offline: the server session simply expires.
        }
        Unit
    }

    /**
     * Deletes the account and everything synced with it (GDPR right to erasure), then forgets it on this phone.
     * The server function only ever deletes the signed-in account.
     */
    suspend fun deleteAccount(): AccountResult {
        val token = accessToken() ?: return AccountResult.Failed("Reconnecte-toi pour supprimer ton compte.")
        return lock.withLock {
            try {
                val (code, body) = post("/rest/v1/rpc/delete_my_account", buildJsonObject {}, token)
                if (code !in 200..299) return@withLock AccountResult.Failed(explain(code, body))
                save(null)
                AccountResult.SignedIn
            } catch (e: IOException) {
                AccountResult.Failed("Serveur injoignable. Vérifie ta connexion.")
            }
        }
    }

    private fun save(session: AccountSession?) {
        _session.value = session
        runCatching {
            if (session == null) file.delete() else file.writeText(json.encodeToString(AccountSession.serializer(), session))
        }
    }

    private suspend fun get(path: String, token: String): Pair<Int, JsonObject> = withContext(Dispatchers.IO) {
        val request = Request.Builder()
            .url("$baseUrl/auth/v1/$path")
            .header("apikey", key)
            .header("Authorization", "Bearer $token")
            .get()
            .build()
        http.newCall(request).execute().use { response ->
            val text = response.body?.string().orEmpty()
            response.code to (runCatching { json.parseToJsonElement(text).jsonObject }.getOrNull() ?: JsonObject(emptyMap()))
        }
    }

    /** `path` is relative to the Auth API (`/auth/v1/`), or to the server root when it starts with `/`. */
    private suspend fun post(path: String, body: JsonObject, token: String? = null): Pair<Int, JsonObject> = withContext(Dispatchers.IO) {
        val request = Request.Builder()
            .url(if (path.startsWith("/")) "$baseUrl$path" else "$baseUrl/auth/v1/$path")
            .header("apikey", key)
            .apply { if (token != null) header("Authorization", "Bearer $token") }
            .post(body.toString().toRequestBody("application/json".toMediaType()))
            .build()
        http.newCall(request).execute().use { response ->
            val text = response.body?.string().orEmpty()
            response.code to (runCatching { json.parseToJsonElement(text).jsonObject }.getOrNull() ?: JsonObject(emptyMap()))
        }
    }

    private fun JsonObject.string(name: String) = runCatching { this[name]?.jsonPrimitive?.contentOrNull }.getOrNull()

    /** La réponse contient une session seulement si l'adresse est déjà confirmée. */
    private fun JsonObject.toSession(): AccountSession? {
        val access = string("access_token") ?: return null
        val refresh = string("refresh_token") ?: return null
        val user = runCatching { this["user"]!!.jsonObject }.getOrNull() ?: return null
        val seconds = runCatching { this["expires_in"]?.jsonPrimitive?.longOrNull }.getOrNull() ?: 3600
        return AccountSession(user.string("id") ?: return null, user.string("email").orEmpty(), access, refresh, now() + seconds * 1000)
    }

    private fun explain(code: Int, body: JsonObject): String = when (body.string("error_code")) {
        "invalid_credentials" -> "E-mail ou mot de passe incorrect"
        "email_not_confirmed" -> "Confirme d'abord ton adresse avec le lien reçu par e-mail"
        "user_already_exists", "email_exists" -> "Un compte existe déjà avec cet e-mail"
        "weak_password" -> "Mot de passe trop faible : prends-en un plus long"
        "email_address_invalid", "validation_failed" -> "Adresse e-mail ou mot de passe invalide"
        "over_email_send_rate_limit", "over_request_rate_limit" -> "Trop d'essais. Réessaie dans quelques minutes."
        "signup_disabled", "email_provider_disabled" -> "La création de compte est fermée pour le moment."
        "user_banned" -> "Ce compte est suspendu."
        "captcha_failed" -> "Vérification anti-robot échouée. Réessaie."
        "email_address_not_authorized" -> "Cette adresse ne peut pas recevoir d'e-mail de confirmation."
        "session_not_found", "refresh_token_not_found" -> "Session expirée : reconnecte-toi."
        else -> "Le serveur a refusé la demande (erreur $code)"
    }

    private companion object {
        const val REFRESH_MARGIN_MS = 60_000L
    }
}

/** Links that finish an email confirmation, and the parameters Supabase put in them. */
object EmailLink {
    private const val WEB = "https://unison.lthb.fr/auth/confirm"
    private const val APP = "unison://auth/callback"

    fun matches(text: String): Boolean = text.startsWith(WEB) || text.startsWith(APP)

    /** Parameters from the fragment (App Link) or the query string (unison://), or null for another link. */
    fun params(link: String): Map<String, String>? {
        if (!matches(link)) return null
        val raw = link.substringAfter('#', "").ifEmpty { link.substringAfter('?', "") }
        return raw.split('&').mapNotNull { pair ->
            val name = pair.substringBefore('=', "")
            if (name.isEmpty()) null else name to java.net.URLDecoder.decode(pair.substringAfter('='), "UTF-8")
        }.toMap()
    }
}
