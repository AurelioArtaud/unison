package fr.lulu.unison.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import fr.lulu.unison.R
import fr.lulu.unison.model.BlindConfig
import fr.lulu.unison.model.BlindGame
import fr.lulu.unison.model.BlindPhase
import fr.lulu.unison.model.BlindScore
import fr.lulu.unison.model.Track
import fr.lulu.unison.ui.AppViewModel
import fr.lulu.unison.ui.LocalNav
import fr.lulu.unison.ui.components.Avatar
import fr.lulu.unison.ui.components.Chip
import fr.lulu.unison.ui.components.Cover
import fr.lulu.unison.ui.components.GlassButton
import fr.lulu.unison.ui.components.GlassPanel
import fr.lulu.unison.ui.components.Glyph
import fr.lulu.unison.ui.components.IconBtn
import fr.lulu.unison.ui.components.PrimaryButton
import fr.lulu.unison.ui.components.pressable
import fr.lulu.unison.ui.kawarp.KawarpBackground
import fr.lulu.unison.ui.theme.Ink
import fr.lulu.unison.ui.theme.Radius
import fr.lulu.unison.ui.theme.Type
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

private val Good = Color(0xFF4CD27A)

/**
 * Réglages d'un blind test sur [tracks] (une playlist) : nombre de manches et durée de l'extrait.
 * Seul, la partie démarre aussitôt ; pour jouer à plusieurs, on ouvre d'abord la session (« Inviter »).
 */
@Composable
fun BlindSetupSheet(tracks: List<Track>, vm: AppViewModel, onDismiss: () -> Unit, showInvite: Boolean = true) {
    val nav = LocalNav.current
    val snap by vm.snapshot.collectAsStateWithLifecycle()
    val playable = remember(tracks) { tracks.distinctBy { it.title.trim().lowercase() + "|" + it.artist.trim().lowercase() } }
    val roundChoices = remember(playable) {
        (listOf(5, 10, 15, 20, 30).filter { it < playable.size } + playable.size).distinct().filter { it <= 50 || it == playable.size }
    }
    var rounds by remember(roundChoices) { mutableStateOf(roundChoices.lastOrNull { it <= 10 } ?: roundChoices.first()) }
    var clip by remember { mutableStateOf(20) }
    Sheet(onDismiss) {
        Column(Modifier.padding(horizontal = 22.dp)) {
            Text("Blind test", style = Type.Heading, color = Ink.Primary, modifier = Modifier.padding(top = 6.dp))
            Text(
                "Un extrait au hasard de la playlist : trouve le titre avant les autres. Plus tu réponds vite, plus tu marques.",
                style = Type.Body, color = Ink.Secondary, modifier = Modifier.padding(top = 6.dp),
            )
            Text("Manches", style = Type.Label, color = Ink.Tertiary, modifier = Modifier.padding(top = 18.dp, bottom = 8.dp))
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                roundChoices.forEach { n -> Chip(if (n == playable.size) "Toutes ($n)" else "$n", rounds == n, { rounds = n }) }
            }
            Text("Durée de l'extrait", style = Type.Label, color = Ink.Tertiary, modifier = Modifier.padding(top = 16.dp, bottom = 8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(10, 20, 30).forEach { s -> Chip("$s s", clip == s, { clip = s }) }
            }
            Spacer(Modifier.height(14.dp))
            Text(
                if (snap.shared) "${snap.members.size} joueurs dans la session" else "Seul pour l'instant : invite des amis avec un QR code pour jouer à plusieurs.",
                style = Type.Caption, color = Ink.Tertiary,
            )
            Spacer(Modifier.height(16.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (showInvite) GlassButton("Inviter", { onDismiss(); nav.together() }, Modifier.weight(1f), icon = R.drawable.ic_qrcode_line)
                PrimaryButton(
                    "Lancer", { vm.startBlindTest(playable, BlindConfig(rounds, clip)); onDismiss() },
                    Modifier.weight(1f), icon = R.drawable.ic_play_fill, enabled = playable.size >= 4,
                )
            }
            if (playable.size < 4) {
                Text("Il faut au moins 4 titres différents dans la playlist.", style = Type.Caption, color = Ink.Danger, modifier = Modifier.padding(top = 8.dp))
            }
        }
    }
}

/** Choix de la liste sur laquelle jouer (favoris ou playlist d'au moins 4 titres), depuis l'écran Écouter ensemble. */
@Composable
fun BlindPlaylistPicker(vm: AppViewModel, onPicked: (List<Track>) -> Unit, onDismiss: () -> Unit) {
    val playlists by vm.playlists.collectAsStateWithLifecycle()
    val favorites by vm.favorites.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val usable = playlists.filter { it.count >= 4 }
    Sheet(onDismiss) {
        Text("Blind test sur…", style = Type.Heading, color = Ink.Primary, modifier = Modifier.padding(horizontal = 22.dp, vertical = 10.dp))
        Column(Modifier.verticalScroll(rememberScrollState())) {
            if (favorites.size >= 4) SheetAction(R.drawable.ic_heart_fill, "Favoris", detail = "${favorites.size}") { onPicked(favorites) }
            usable.forEach { p ->
                SheetAction(R.drawable.ic_queue_line, p.name, detail = "${p.count}") {
                    scope.launch { onPicked(vm.playlistTracks(p.pid).first().map { it.track.toTrack() }) }
                }
            }
            if (usable.isEmpty() && favorites.size < 4) {
                Text(
                    "Il faut une playlist (ou des favoris) avec au moins 4 titres.",
                    style = Type.Body, color = Ink.Secondary, modifier = Modifier.padding(horizontal = 22.dp, vertical = 12.dp),
                )
            }
        }
    }
}

/** L'écran de la partie, plein écran par-dessus l'app : manche en cours, révélation, puis classement. */
@Composable
fun BlindTestScreen(game: BlindGame, vm: AppViewModel) {
    val snap by vm.snapshot.collectAsStateWithLifecycle()
    var now by remember { mutableLongStateOf(vm.hostNow()) }
    LaunchedEffect(Unit) {
        while (true) { now = vm.hostNow(); delay(100) }
    }
    var leaving by remember { mutableStateOf(false) }
    val me = vm.myId
    BackHandler { leaving = true }

    val settings by vm.settings.collectAsStateWithLifecycle()
    // Même fond animé que le reste de l'app. La pochette ne sert qu'à la révélation : avant, elle donnerait la réponse.
    val revealedCover = game.current?.track?.cover?.takeIf { game.phase == BlindPhase.REVEAL }
    // Plein écran opaque : il capte aussi les touches, pour que l'app en dessous ne réagisse pas.
    Box(Modifier.fillMaxSize().background(Ink.Canvas).pointerInput(Unit) {}) {
        KawarpBackground(revealedCover, Modifier.fillMaxSize(), dim = 0.6f, animated = settings.animatedBackground)
        BlindContent(game, vm, snap.members.size, now, me, onLeave = { leaving = true })
    }

    if (leaving) {
        if (vm.isHost) Confirm("Arrêter la partie ?", "Elle s'arrête pour tout le monde.", "Arrêter", onDismiss = { leaving = false }) {
            leaving = false; vm.endBlindTest()
        } else Confirm("Quitter la partie ?", "Tu quittes aussi la session de ${snap.hostName}.", "Quitter", onDismiss = { leaving = false }) {
            leaving = false; vm.leave()
        }
    }
}

@Composable
private fun BlindContent(game: BlindGame, vm: AppViewModel, memberCount: Int, now: Long, me: String, onLeave: () -> Unit) {
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().height(56.dp).padding(start = 20.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (game.phase == BlindPhase.DONE) "Classement" else "Manche ${game.round + 1} / ${game.rounds.size}",
                style = Type.Title, color = Ink.Primary, modifier = Modifier.weight(1f),
            )
            game.scores.firstOrNull { it.memberId == me }?.let {
                Text("${it.points} pts", style = Type.Label, color = Ink.Accent)
            }
            IconBtn(R.drawable.ic_close_line, "Quitter la partie", onLeave, background = Ink.Fill)
        }
        when (game.phase) {
            BlindPhase.GUESS -> GuessPhase(game, me, now, memberCount = memberCount, onAnswer = { vm.answerBlind(game.round, it) })
            BlindPhase.REVEAL -> RevealPhase(game, me, now)
            BlindPhase.DONE -> DonePhase(game, me, isHost = vm.isHost, vm = vm)
        }
    }
}

@Composable
private fun GuessPhase(game: BlindGame, me: String, now: Long, memberCount: Int, onAnswer: (Int) -> Unit) {
    val round = game.current ?: return
    val mine = game.guessOf(me)
    val countdown = game.roundStartMs - now
    Column(Modifier.fillMaxSize().padding(horizontal = 20.dp)) {
        if (countdown > 0) {
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text("Prêt ?", style = Type.Heading, color = Ink.Secondary)
                    Text(((countdown + 999) / 1000).toString(), style = Type.Hero.copy(fontSize = 96.sp), color = Ink.Primary)
                }
            }
            return@Column
        }
        val total = game.config.clipMs.coerceAtLeast(1)
        val left = (game.deadlineMs - now).coerceIn(0, total)
        Box(Modifier.fillMaxWidth().height(6.dp).clip(Radius.Pill).background(Ink.FillStrong)) {
            Box(Modifier.fillMaxWidth(left.toFloat() / total).height(6.dp).clip(Radius.Pill).background(if (left < 5_000) Ink.Danger else Ink.Accent))
        }
        Spacer(Modifier.height(6.dp))
        Text("${(left + 999) / 1000} s", style = Type.Caption, color = Ink.Tertiary, modifier = Modifier.align(Alignment.End))
        Spacer(Modifier.weight(1f))
        Glyph(R.drawable.ic_headphone_fill, tint = Ink.Accent, size = 56.dp, modifier = Modifier.align(Alignment.CenterHorizontally))
        Text(
            "Quel est ce titre ?", style = Type.Hero, color = Ink.Primary, textAlign = TextAlign.Center,
            modifier = Modifier.fillMaxWidth().padding(top = 14.dp),
        )
        Text(
            if (mine == null) "Réponds vite : les points baissent avec le temps"
            else "Réponse envoyée · ${game.guesses.size}/$memberCount ont répondu",
            style = Type.Body, color = Ink.Secondary, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
        )
        Spacer(Modifier.weight(1f))
        round.choices.forEachIndexed { i, label ->
            ChoiceButton(
                label = label, letter = 'A' + i,
                background = if (mine?.choice == i) Ink.Accent.copy(alpha = 0.35f) else Ink.Fill,
                enabled = mine == null,
            ) { onAnswer(i) }
            Spacer(Modifier.height(10.dp))
        }
        Spacer(Modifier.height(10.dp))
    }
}

@Composable
private fun RevealPhase(game: BlindGame, me: String, now: Long) {
    val round = game.current ?: return
    val mine = game.guessOf(me)
    val won = mine != null && mine.choice == round.correct
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Spacer(Modifier.height(8.dp))
        Cover(round.track.cover, 200.dp, shape = Radius.Art)
        Text(round.track.title, style = Type.Heading, color = Ink.Primary, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 16.dp), maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(round.track.artist, style = Type.Title, color = Ink.Secondary, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.height(14.dp))
        Text(
            when {
                mine == null -> "Pas de réponse"
                won -> "+${mine.points} pts"
                else -> "Raté"
            },
            style = Type.Heading, color = if (won) Good else if (mine == null) Ink.Tertiary else Ink.Danger,
        )
        if (won && mine != null) Text("en ${"%.1f".format(mine.elapsedMs / 1000.0)} s", style = Type.Caption, color = Ink.Tertiary)
        // La série ne rapporte rien : elle est là pour le plaisir de la voir grandir.
        val streak = game.scores.firstOrNull { it.memberId == me }?.streak ?: 0
        if (streak >= 2) StreakBadge(streak, Modifier.padding(top = 10.dp))
        Spacer(Modifier.height(18.dp))
        Scoreboard(game, me, limit = 5, gained = game.guesses.associate { it.memberId to it.points })
        Spacer(Modifier.height(14.dp))
        val seconds = ((game.deadlineMs - now).coerceAtLeast(0) + 999) / 1000
        Text(
            if (game.isLast) "Classement dans $seconds s" else "Manche suivante dans $seconds s",
            style = Type.Caption, color = Ink.Tertiary,
        )
        Spacer(Modifier.height(20.dp))
    }
}

@Composable
private fun DonePhase(game: BlindGame, me: String, isHost: Boolean, vm: AppViewModel) {
    val ranking = game.ranking
    val rank = ranking.indexOfFirst { it.memberId == me } + 1
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Spacer(Modifier.height(6.dp))
        if (ranking.isNotEmpty()) Podium(ranking.take(3), me)
        if (rank > 0) {
            Text(
                if (rank == 1) "Tu gagnes !" else "Tu termines ${rank}e sur ${ranking.size}",
                style = Type.Heading, color = Ink.Primary, modifier = Modifier.padding(top = 18.dp),
            )
        }
        Spacer(Modifier.height(14.dp))
        Scoreboard(game, me, limit = Int.MAX_VALUE, gained = emptyMap(), detailed = true)
        Spacer(Modifier.height(18.dp))
        StreakStats(game, me)
        Spacer(Modifier.height(20.dp))
        val tracks = remember(game) { game.rounds.map { it.track } }
        if (isHost) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                GlassButton("Terminer", { vm.endBlindTest() }, Modifier.weight(1f))
                PrimaryButton(
                    "Rejouer", { vm.endBlindTest(); vm.startBlindTest(tracks, game.config) },
                    Modifier.weight(1f), icon = R.drawable.ic_refresh_line, enabled = tracks.size >= 4,
                )
            }
        } else {
            Text("L'hôte peut relancer une partie.", style = Type.Caption, color = Ink.Tertiary)
            Spacer(Modifier.height(10.dp))
            GlassButton("Quitter la session", { vm.leave() }, Modifier.fillMaxWidth(), icon = R.drawable.ic_exit_line, tint = Ink.Danger)
        }
        Spacer(Modifier.height(20.dp))
    }
}

/** Les trois premiers : le premier au centre et en plus grand, comme un podium. */
@Composable
private fun Podium(top: List<BlindScore>, me: String) {
    // Ordre d'affichage : 2e, 1er, 3e.
    val order = listOfNotNull(top.getOrNull(1)?.let { 2 to it }, top.getOrNull(0)?.let { 1 to it }, top.getOrNull(2)?.let { 3 to it })
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.Bottom) {
        order.forEach { (place, s) ->
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(listOf("", "1", "2", "3")[place], style = Type.Hero, color = if (place == 1) Ink.Accent else Ink.Secondary)
                Avatar(s.name, s.color, size = if (place == 1) 72.dp else 56.dp)
                Text(
                    s.name + if (s.memberId == me) " (toi)" else "", style = Type.Row, color = Ink.Primary, maxLines = 1,
                    overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 8.dp),
                )
                Text("${s.points} pts", style = Type.Label, color = Ink.Secondary)
                Spacer(Modifier.height(if (place == 1) 20.dp else if (place == 2) 10.dp else 0.dp))
            }
        }
    }
}

/** Classement. [gained] : points marqués à la manche qui vient de se jouer (affichés en vert). */
@Composable
private fun Scoreboard(game: BlindGame, me: String, limit: Int, gained: Map<String, Int>, detailed: Boolean = false) {
    val ranking = game.ranking
    GlassPanel(Modifier.fillMaxWidth()) {
        ranking.take(limit).forEachIndexed { i, s ->
            Row(Modifier.fillMaxWidth().heightIn(min = 54.dp).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("${i + 1}", style = Type.Title, color = if (i == 0) Ink.Accent else Ink.Tertiary, modifier = Modifier.width(26.dp))
                Avatar(s.name, s.color, size = 32.dp)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(s.name + if (s.memberId == me) " (toi)" else "", style = Type.Row, color = Ink.Primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (detailed) {
                        val avg = s.averageMs?.let { " · ${"%.1f".format(it / 1000.0)} s en moyenne" }.orEmpty()
                        Text("${s.correct}/${game.rounds.size} bonnes réponses$avg", style = Type.Caption, color = Ink.Tertiary)
                    }
                }
                val g = gained[s.memberId] ?: 0
                if (g > 0) Text("+$g", style = Type.Label, color = Good, modifier = Modifier.padding(end = 10.dp))
                Text("${s.points}", style = Type.Title, color = Ink.Primary)
            }
        }
        if (ranking.size > limit) Text("+ ${ranking.size - limit} autres", style = Type.Caption, color = Ink.Tertiary, modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp))
    }
}

/** Pastille « série de N » : la série en cours, sans effet sur les points. */
@Composable
private fun StreakBadge(streak: Int, modifier: Modifier = Modifier) {
    Row(
        modifier.clip(Radius.Pill).background(Ink.Accent.copy(alpha = 0.18f)).padding(horizontal = 14.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(R.drawable.ic_sparkles_fill, tint = Ink.Accent, size = 16.dp)
        Spacer(Modifier.width(8.dp))
        Text("Série de $streak", style = Type.Label, color = Ink.Accent)
    }
}

/**
 * Stats de série en fin de partie : la meilleure série de la partie en grand, puis pour chaque joueur la frise
 * de ses manches (vert = trouvé, rouge = raté) et sa plus longue série. Aucun point n'en dépend.
 */
@Composable
private fun StreakStats(game: BlindGame, me: String) {
    val players = game.ranking
    val best = players.maxOfOrNull { it.bestStreak } ?: 0
    Column(Modifier.fillMaxWidth()) {
        Text("Séries", style = Type.Heading, color = Ink.Primary, modifier = Modifier.padding(start = 4.dp, bottom = 8.dp))
        GlassPanel(Modifier.fillMaxWidth(), padding = PaddingValues(16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Glyph(R.drawable.ic_sparkles_fill, tint = Ink.Accent, size = 28.dp)
                Spacer(Modifier.width(12.dp))
                Column {
                    Text(
                        if (best == 0) "Aucune bonne réponse" else "Meilleure série : $best",
                        style = Type.Title, color = Ink.Primary,
                    )
                    val holders = players.filter { best > 0 && it.bestStreak == best }
                    if (holders.isNotEmpty()) {
                        Text(holders.joinToString(" · ") { it.name }, style = Type.Caption, color = Ink.Secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            players.forEach { s ->
                Spacer(Modifier.height(14.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        s.name + if (s.memberId == me) " (toi)" else "", style = Type.Row, color = Ink.Primary,
                        modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    Text("meilleure : ${s.bestStreak}", style = Type.Caption, color = Ink.Tertiary)
                }
                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    s.history.forEach { ok ->
                        Box(Modifier.weight(1f).height(8.dp).clip(Radius.Pill).background(if (ok) Good else Ink.FillStrong))
                    }
                }
            }
        }
    }
}

@Composable
private fun ChoiceButton(label: String, letter: Char, background: Color, enabled: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).clip(Radius.Panel).background(background)
            .border(0.5.dp, Ink.Hairline, Radius.Panel).pressable(enabled = enabled, scale = 0.985f, onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(letter.toString(), style = Type.Title, color = Ink.Tertiary, modifier = Modifier.width(28.dp))
        Text(label, style = Type.Row, color = Ink.Primary, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}
