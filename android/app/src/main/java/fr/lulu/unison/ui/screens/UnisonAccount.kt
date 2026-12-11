package fr.lulu.unison.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import fr.lulu.unison.account.AccountResult
import fr.lulu.unison.ui.AppViewModel
import fr.lulu.unison.ui.components.GlassButton
import fr.lulu.unison.ui.components.GlassPanel
import fr.lulu.unison.ui.components.PrimaryButton
import fr.lulu.unison.ui.theme.Ink
import fr.lulu.unison.ui.theme.Radius
import fr.lulu.unison.ui.theme.Type
import kotlinx.coroutines.launch

/** Page « Compte Unison » : se connecter, créer un compte, se déconnecter. */
@Composable
fun UnisonAccountPanel(vm: AppViewModel) {
    val session by vm.account.session.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }

    fun submit(create: Boolean) {
        busy = true
        message = null
        scope.launch {
            val result = if (create) vm.account.signUp(email, password) else vm.account.signIn(email, password)
            busy = false
            when (result) {
                AccountResult.SignedIn -> password = ""
                AccountResult.ConfirmEmail -> message = "Regarde tes e-mails : clique sur le lien reçu, puis reviens te connecter."
                is AccountResult.Failed -> message = result.message
            }
        }
    }

    GlassPanel(Modifier.fillMaxWidth(), padding = PaddingValues(16.dp)) {
        val s = session
        if (s != null) {
            Text(s.email, style = Type.Row, color = Ink.Primary)
            val sync by vm.librarySync.ui.collectAsStateWithLifecycle()
            Text(
                when {
                    sync.busy -> "Synchronisation…"
                    sync.error != null -> sync.error!!
                    sync.lastAt == 0L -> "Connecté"
                    else -> "Bibliothèque à jour"
                },
                style = Type.Caption, color = Ink.Tertiary, modifier = Modifier.padding(top = 4.dp),
            )
            Text(
                "Ton historique, tes favoris et tes playlists se synchronisent avec tes autres appareils.",
                style = Type.Caption, color = Ink.Tertiary, modifier = Modifier.padding(top = 8.dp),
            )
            Spacer(Modifier.height(14.dp))
            PrimaryButton("Synchroniser maintenant", { scope.launch { vm.librarySync.run() } }, Modifier.fillMaxWidth(), enabled = !sync.busy)
            Spacer(Modifier.height(10.dp))
            GlassButton("Se déconnecter", { scope.launch { vm.account.signOut() } }, Modifier.fillMaxWidth(), tint = Ink.Danger)
        } else {
            val ready = !busy && '@' in email && password.length >= 6
            Field(email, { email = it.trim() }, "E-mail", KeyboardType.Email)
            Spacer(Modifier.height(10.dp))
            Field(password, { password = it }, "Mot de passe (6 caractères minimum)", KeyboardType.Password)
            message?.let { Text(it, style = Type.Caption, color = Ink.Secondary, modifier = Modifier.padding(top = 10.dp)) }
            Spacer(Modifier.height(14.dp))
            PrimaryButton(if (busy) "Connexion…" else "Se connecter", { submit(create = false) }, Modifier.fillMaxWidth(), enabled = ready)
            Spacer(Modifier.height(10.dp))
            GlassButton("Créer un compte", { submit(create = true) }, Modifier.fillMaxWidth(), enabled = ready)
        }
    }
}

@Composable
private fun Field(value: String, onChange: (String) -> Unit, hint: String, type: KeyboardType) {
    Box(Modifier.fillMaxWidth().height(50.dp).clip(Radius.Control).background(Ink.FillHover).padding(horizontal = 14.dp), contentAlignment = Alignment.CenterStart) {
        if (value.isEmpty()) Text(hint, style = Type.Row, color = Ink.Tertiary)
        BasicTextField(
            value = value,
            onValueChange = { onChange(it.take(120)) },
            singleLine = true,
            textStyle = Type.Row.copy(color = Ink.Primary),
            cursorBrush = SolidColor(Ink.Accent),
            keyboardOptions = KeyboardOptions(keyboardType = type, autoCorrectEnabled = false),
            visualTransformation = if (type == KeyboardType.Password) PasswordVisualTransformation() else VisualTransformation.None,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}
