package fr.lulu.unison.ui.screens

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import fr.lulu.unison.R
import fr.lulu.unison.ui.AppViewModel
import fr.lulu.unison.ui.components.GlassPanel
import fr.lulu.unison.ui.components.Glyph
import fr.lulu.unison.ui.components.pressable
import fr.lulu.unison.ui.theme.Ink
import fr.lulu.unison.ui.theme.Type

/** « Écouter sur » : ce téléphone, ou un autre appareil du compte ouvert en ce moment. */
@Composable
fun DeviceSheet(vm: AppViewModel, onDismiss: () -> Unit) {
    val devices by vm.remoteDevices.collectAsStateWithLifecycle()
    val target by vm.remoteTarget.collectAsStateWithLifecycle()
    Sheet(onDismiss) {
        Text("Écouter sur", style = Type.Heading, color = Ink.Primary, modifier = Modifier.padding(horizontal = 22.dp, vertical = 10.dp))
        SheetAction(R.drawable.ic_phone_line, "Ce téléphone", tint = if (target == null) Ink.Accent else Ink.Primary) {
            vm.playOn(null); onDismiss()
        }
        devices.forEach { d ->
            val tint = when { target == d.id -> Ink.Accent; d.pickable -> Ink.Primary; else -> Ink.Tertiary }
            SheetAction(R.drawable.ic_headphone_line, d.name, tint = tint, detail = if (d.pickable) null else "À mettre à jour") {
                if (d.pickable) { vm.playOn(d.id); onDismiss() }
            }
        }
        if (devices.isEmpty()) Text(
            "Ouvre Unison sur ton PC, avec le même compte.",
            style = Type.Body, color = Ink.Tertiary, modifier = Modifier.padding(horizontal = 22.dp, vertical = 10.dp),
        )
    }
}

/**
 * Sur l'accueil, quand un autre appareil est ouvert : où la musique se joue, et de quoi en changer, même si rien ne
 * joue sur ce téléphone. Rien sinon.
 */
@Composable
fun DevicePill(vm: AppViewModel, modifier: Modifier = Modifier) {
    val devices by vm.remoteDevices.collectAsStateWithLifecycle()
    val target by vm.remoteTarget.collectAsStateWithLifecycle()
    val canPick by vm.canPickDevice.collectAsStateWithLifecycle()
    var choosing by remember { mutableStateOf(false) }
    if (choosing) DeviceSheet(vm, onDismiss = { choosing = false })
    val pickable = devices.filter { it.pickable }
    // Invité d'une session, à plusieurs, ou invitation en cours : choisir un appareil ne ferait rien.
    if (pickable.isEmpty() || !canPick) return
    val chosen = pickable.firstOrNull { it.id == target }
    val playing = pickable.firstOrNull { it.playing }
    GlassPanel(modifier.fillMaxWidth().pressable(scale = 0.99f) { choosing = true }, padding = PaddingValues(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Glyph(R.drawable.ic_headphone_line, tint = if (chosen != null) Ink.Accent else Ink.Primary, size = 20.dp)
            Spacer(Modifier.width(12.dp))
            Text(
                when {
                    chosen != null -> "Écoute sur ${chosen.name}"
                    playing != null -> "${playing.name} joue de la musique · le piloter"
                    else -> "${pickable.first().name} est connecté · choisir où écouter"
                },
                style = Type.Row, color = if (chosen != null) Ink.Accent else Ink.Primary,
            )
        }
    }
}
