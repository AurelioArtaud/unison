package fr.lulu.unison.ui.screens

import android.content.Intent
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import fr.lulu.unison.R
import fr.lulu.unison.ui.AppViewModel
import fr.lulu.unison.ui.LocalBottomInset
import fr.lulu.unison.ui.LocalNav
import fr.lulu.unison.ui.LocalReduceMotion
import fr.lulu.unison.ui.WrappedEntry
import fr.lulu.unison.ui.components.Cover
import fr.lulu.unison.ui.components.GlassButton
import fr.lulu.unison.ui.components.Glyph
import fr.lulu.unison.ui.components.IconBtn
import fr.lulu.unison.ui.components.Notice
import fr.lulu.unison.ui.components.PrimaryButton
import fr.lulu.unison.ui.components.Spinner
import fr.lulu.unison.ui.components.TopBar
import fr.lulu.unison.ui.components.pressable
import fr.lulu.unison.ui.theme.Ink
import fr.lulu.unison.ui.theme.Radius
import fr.lulu.unison.ui.theme.Type
import fr.lulu.unison.wrapped.Persona
import fr.lulu.unison.wrapped.Wrapped
import fr.lulu.unison.wrapped.WrappedPeriod
import fr.lulu.unison.wrapped.WrappedShare
import fr.lulu.unison.wrapped.WrappedStats
import kotlinx.coroutines.launch

/** Ouvre la feuille de partage Android avec l'invitation au quiz de ce Wrapped. */
fun shareWrappedQuiz(context: android.content.Context, vm: AppViewModel, w: Wrapped) {
    val send = Intent(Intent.ACTION_SEND).apply {
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, WrappedShare.message(vm.wrappedCard(w)))
    }
    context.startActivity(Intent.createChooser(send, "Défier mes amis"))
}

/** Lit un quiz Wrapped dans le presse-papiers (le message partagé par un ami) et l'ouvre. */
fun pasteWrappedQuiz(context: android.content.Context, vm: AppViewModel, open: (String) -> Unit) {
    val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
    val text = clipboard?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
    val data = WrappedShare.extract(text)
    when {
        data == null -> vm.toast("Aucun quiz copié : copie le message de ton ami d'abord")
        WrappedShare.decode(data) == null -> vm.toast("Ce quiz est illisible")
        else -> open(data)
    }
}

private val Gradients = listOf(
    listOf(Color(0xFF7C3AED), Color(0xFFEC4899)),
    listOf(Color(0xFF0EA5E9), Color(0xFF6366F1)),
    listOf(Color(0xFF14B8A6), Color(0xFF84CC16)),
    listOf(Color(0xFFF97316), Color(0xFFEF4444)),
)

private fun gradientFor(period: WrappedPeriod) = Gradients[((period.month ?: 0) + period.year) % Gradients.size]

private fun title(period: WrappedPeriod) = if (period.isYear) "Ton année ${period.year}" else period.label.replaceFirstChar { it.uppercase() }

// --- Accueil : bandeau ---

/**
 * Bandeau de l'accueil : un Wrapped prêt qu'on n'a pas encore ouvert (dégradé animé), ou, sinon, un accès discret
 * à la liste quand il y en a.
 */
@Composable
fun WrappedBanner(vm: AppViewModel, modifier: Modifier = Modifier) {
    val home by vm.wrappedHome.collectAsStateWithLifecycle()
    val nav = LocalNav.current
    val banner = home.banner
    if (banner != null) {
        val shift by rememberInfiniteTransition(label = "bandeau").animateFloat(
            0f, 1f, infiniteRepeatable(tween(6_000, easing = LinearEasing)), label = "decalage",
        )
        val still = LocalReduceMotion.current
        val colors = gradientFor(banner.period)
        Box(
            modifier.fillMaxWidth().clip(Radius.Panel)
                .background(
                    // Le dégradé est cyclique et glisse d'exactement sa longueur : la boucle est sans couture.
                    Brush.linearGradient(
                        colors + colors.first(),
                        start = Offset(if (still) 0f else shift * 600f, if (still) 0f else shift * 300f),
                        end = Offset((if (still) 0f else shift * 600f) + 600f, (if (still) 0f else shift * 300f) + 300f),
                        tileMode = androidx.compose.ui.graphics.TileMode.Repeated,
                    ),
                )
                .pressable(scale = 0.98f) { nav.wrappedStory(banner.period.key) },
        ) {
            Sparkles(Modifier.matchParentSize(), count = 14, seed = banner.period.year)
            Row(Modifier.padding(horizontal = 18.dp, vertical = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("WRAPPED", style = Type.Caption, color = Color.White.copy(alpha = 0.8f))
                    Text(
                        if (banner.period.isYear) "Ton année en musique est prête" else "Ton ${banner.period.short} en musique est prêt",
                        style = Type.Title, color = Color.White, modifier = Modifier.padding(top = 2.dp),
                    )
                    Text("Touche pour le découvrir", style = Type.Body, color = Color.White.copy(alpha = 0.85f), modifier = Modifier.padding(top = 2.dp))
                }
                Glyph(R.drawable.ic_sparkles_fill, tint = Color.White, size = 30.dp)
            }
        }
    } else {
        Row(
            modifier.fillMaxWidth().clip(Radius.Item).background(Ink.Fill).pressable(scale = 0.98f, onClick = nav.wrapped).padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Glyph(R.drawable.ic_sparkles_fill, tint = Ink.Accent, size = 20.dp)
            Spacer(Modifier.width(10.dp))
            Text(if (home.entries.isEmpty()) "Wrapped et quiz d'amis" else "Mes Wrapped", style = Type.Label, color = Ink.Primary, modifier = Modifier.weight(1f))
            Glyph(R.drawable.ic_right_line, tint = Ink.Tertiary, size = 18.dp)
        }
    }
}

// --- Liste ---

@Composable
fun WrappedListScreen(vm: AppViewModel) {
    val nav = LocalNav.current
    val home by vm.wrappedHome.collectAsStateWithLifecycle()
    val context = LocalContext.current
    var confirmClear by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        TopBar("Wrapped", onBack = nav.back)
        if (home.entries.isEmpty()) {
            Notice(
                "Pas encore de Wrapped",
                detail = "Écoute de la musique avec Unison : ton Wrapped du mois est prêt le 1er du mois suivant, et celui de l'année début janvier.",
                icon = R.drawable.ic_sparkles_line,
            )
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                PrimaryButton("Coller un quiz d'ami", { pasteWrappedQuiz(context, vm, nav.quiz) }, icon = R.drawable.ic_link_line)
            }
        } else {
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = LocalBottomInset.current + 24.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                item(key = "paste") {
                    Row(
                        Modifier.fillMaxWidth().clip(Radius.Item).background(Ink.Fill).pressable(scale = 0.98f) { pasteWrappedQuiz(context, vm, nav.quiz) }.padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Glyph(R.drawable.ic_link_line, tint = Ink.Accent, size = 20.dp)
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text("Coller un quiz d'ami", style = Type.Label, color = Ink.Primary)
                            Text("Copie le message reçu, puis touche ici", style = Type.Caption, color = Ink.Tertiary)
                        }
                    }
                }
                items(home.entries, key = { it.period.key }) { e -> WrappedCardRow(e) { nav.wrappedStory(e.period.key) } }
                item(key = "clear") {
                    Box(Modifier.fillMaxWidth().padding(top = 18.dp), contentAlignment = Alignment.Center) {
                        GlassButton(
                            if (confirmClear) "Appuie encore pour effacer" else "Effacer les données du Wrapped",
                            { if (confirmClear) { vm.clearWrappedData(); confirmClear = false } else confirmClear = true },
                            tint = if (confirmClear) Ink.Danger else Ink.Secondary,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun WrappedCardRow(e: WrappedEntry, onClick: () -> Unit) {
    val colors = gradientFor(e.period)
    Box(
        Modifier.fillMaxWidth().height(if (e.period.isYear) 112.dp else 84.dp).clip(Radius.Panel)
            .background(Brush.linearGradient(if (e.ready) colors else colors.map { it.copy(alpha = 0.45f) }))
            .pressable(scale = 0.98f, onClick = onClick),
    ) {
        Row(Modifier.fillMaxSize().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(title(e.period), style = if (e.period.isYear) Type.Section else Type.Title, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    when {
                        !e.ready && e.period.isYear -> "Aperçu · le Wrapped complet arrive le 1er janvier"
                        !e.ready -> "Aperçu · le Wrapped complet arrive le 1er du mois prochain"
                        else -> WrappedStats.plural(e.plays, "écoute")
                    },
                    style = Type.Body, color = Color.White.copy(alpha = 0.85f), maxLines = 2,
                )
            }
            if (e.ready && !e.seen) {
                Text(
                    "Nouveau", style = Type.Caption, color = Color.Black,
                    modifier = Modifier.clip(Radius.Pill).background(Color.White).padding(horizontal = 10.dp, vertical = 4.dp),
                )
            } else {
                Glyph(R.drawable.ic_right_line, tint = Color.White.copy(alpha = 0.8f), size = 20.dp)
            }
        }
    }
}

// --- Story ---

private enum class Slide { Intro, Minutes, TopArtist, Artists, TopTrack, Tracks, Hours, Days, Discover, Months, Persona, Final }

private const val SLIDE_MS = 6_500

private fun slidesOf(w: Wrapped): List<Slide> = buildList {
    add(Slide.Intro); add(Slide.Minutes); add(Slide.TopArtist)
    if (w.topArtists.size >= 2) add(Slide.Artists)
    add(Slide.TopTrack)
    if (w.topTracks.size >= 2) add(Slide.Tracks)
    add(Slide.Hours); add(Slide.Days)
    if (w.newArtists > 0) add(Slide.Discover)
    if (w.period.isYear) add(Slide.Months)
    add(Slide.Persona); add(Slide.Final)
}

private fun palette(slide: Slide) = when (slide) {
    Slide.Intro -> WrappedPalette.Intro
    Slide.Minutes -> WrappedPalette.Minutes
    Slide.TopArtist, Slide.Artists -> WrappedPalette.Artist
    Slide.TopTrack, Slide.Tracks -> WrappedPalette.Tracks
    Slide.Hours, Slide.Months -> WrappedPalette.Hours
    Slide.Days -> WrappedPalette.Days
    Slide.Discover -> WrappedPalette.Discover
    Slide.Persona -> WrappedPalette.Persona
    Slide.Final -> WrappedPalette.Final
}

/**
 * Un Wrapped en pages plein écran, à la manière des stories : une barre par page en haut, un toucher à droite
 * passe à la suivante, à gauche revient, un doigt posé met en pause. Les pages défilent seules.
 */
@Composable
fun WrappedStoryScreen(key: String, vm: AppViewModel) {
    val nav = LocalNav.current
    var wrapped by remember(key) { mutableStateOf<Wrapped?>(null) }
    var loaded by remember(key) { mutableStateOf(false) }
    LaunchedEffect(key) {
        wrapped = vm.wrapped(key)
        loaded = true
        vm.markWrappedSeen(key)
    }
    val w = wrapped
    when {
        w != null -> Story(w, vm)
        !loaded -> Box(Modifier.fillMaxSize().statusBarsPadding(), contentAlignment = Alignment.Center) { Spinner() }
        else -> Column(Modifier.fillMaxSize().statusBarsPadding()) {
            TopBar("Wrapped", onBack = nav.back)
            Notice("Pas assez d'écoutes", detail = "Il faut au moins ${WrappedStats.MIN_PLAYS} écoutes sur la période pour raconter quelque chose.", icon = R.drawable.ic_sparkles_line)
        }
    }
}

@Composable
private fun Story(w: Wrapped, vm: AppViewModel) {
    val nav = LocalNav.current
    val context = LocalContext.current
    val reduce = LocalReduceMotion.current
    val slides = remember(w) { slidesOf(w) }
    var index by rememberSaveable(w.period.key) { mutableStateOf(0) }
    var paused by remember { mutableStateOf(false) }
    val progress = remember { Animatable(0f) }
    var shownIndex by remember { mutableIntStateOf(-1) }
    val last = slides.lastIndex

    // Une seule coroutine mène la page en cours : remise à zéro au changement de page, reprise après une pause.
    LaunchedEffect(index, paused) {
        if (shownIndex != index) { progress.snapTo(0f); shownIndex = index }
        if (!paused && index < last) {
            progress.animateTo(1f, tween((SLIDE_MS * (1f - progress.value)).toInt().coerceAtLeast(1), easing = LinearEasing))
            index += 1
        }
    }

    val slide = slides[index.coerceIn(0, last)]
    Box(
        Modifier.fillMaxSize().pointerInput(last) {
            detectTapGestures(
                onPress = { paused = true; tryAwaitRelease(); paused = false },
                onTap = { at -> if (at.x < size.width * 0.3f) index = (index - 1).coerceAtLeast(0) else index = (index + 1).coerceAtMost(last) },
            )
        },
    ) {
        AuroraBackground(palette(slide))
        AnimatedContent(
            targetState = index,
            modifier = Modifier.fillMaxSize(),
            transitionSpec = {
                if (reduce) EnterTransition.None togetherWith ExitTransition.None
                else {
                    val forward = targetState > initialState
                    (fadeIn(tween(380)) + slideInHorizontally(tween(420)) { if (forward) it / 4 else -it / 4 }) togetherWith
                        (fadeOut(tween(220)) + slideOutHorizontally(tween(320)) { if (forward) -it / 4 else it / 4 })
                }
            },
            label = "page",
        ) { i ->
            SlideContent(slides[i.coerceIn(0, last)], w, vm, onQuiz = { nav.quiz(WrappedShare.encode(vm.wrappedCard(w))) }, onShare = { shareWrappedQuiz(context, vm, w) }, onClose = nav.back)
        }
        // Barre de progression et fermeture, par-dessus.
        Column(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 10.dp, vertical = 8.dp)) {
            Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                slides.indices.forEach { i ->
                    Box(Modifier.weight(1f).height(3.dp).clip(Radius.Pill).background(Color.White.copy(alpha = 0.28f))) {
                        val fill = when { i < index -> 1f; i == index -> if (index == last) 1f else progress.value; else -> 0f }
                        Box(Modifier.fillMaxWidth(fill.coerceIn(0f, 1f)).fillMaxSize().background(Color.White))
                    }
                }
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("UNISON WRAPPED", style = Type.Caption, color = Color.White.copy(alpha = 0.75f), modifier = Modifier.weight(1f).padding(start = 6.dp))
                IconBtn(R.drawable.ic_close_line, "Fermer", nav.back, tint = Color.White)
            }
        }
    }
}

@Composable
private fun SlideContent(slide: Slide, w: Wrapped, vm: AppViewModel, onQuiz: () -> Unit, onShare: () -> Unit, onClose: () -> Unit) {
    val inset = LocalBottomInset.current
    Box(Modifier.fillMaxSize()) {
        if (slide == Slide.Intro || slide == Slide.Discover || slide == Slide.Persona) Sparkles(Modifier.fillMaxSize(), seed = slide.ordinal + 3)
        if (slide == Slide.Final) Confetti()
        Column(
            Modifier.fillMaxSize().statusBarsPadding().padding(top = 64.dp, bottom = inset + 12.dp).padding(horizontal = 26.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            when (slide) {
                Slide.Intro -> IntroSlide(w)
                Slide.Minutes -> MinutesSlide(w)
                Slide.TopArtist -> TopArtistSlide(w)
                Slide.Artists -> ArtistsSlide(w)
                Slide.TopTrack -> TopTrackSlide(w)
                Slide.Tracks -> TracksSlide(w)
                Slide.Hours -> HoursSlide(w)
                Slide.Days -> DaysSlide(w)
                Slide.Discover -> DiscoverSlide(w)
                Slide.Months -> MonthsSlide(w)
                Slide.Persona -> PersonaSlide(w)
                Slide.Final -> FinalSlide(w, onQuiz, onShare, onClose)
            }
        }
    }
}

private val Centered = TextAlign.Center

@Composable
private fun Kicker(text: String, delayMs: Int = 0) =
    Reveal(delayMs) { Text(text, style = WrappedType.Lead, color = WrappedSoft, textAlign = Centered) }

@Composable
private fun IntroSlide(w: Wrapped) {
    Reveal(0) { Text(if (w.period.isYear) "TON ANNÉE" else "TON MOIS", style = Type.Label, color = WrappedSoft) }
    Spacer(Modifier.height(10.dp))
    Reveal(250) { Text("en musique", style = WrappedType.Mid, color = Color.White) }
    Spacer(Modifier.height(18.dp))
    Reveal(650) { Text(w.period.short.replaceFirstChar { it.uppercase() }, style = WrappedType.Display, color = Color.White, textAlign = Centered) }
    if (!w.period.isYear) Reveal(900) { Text("${w.period.year}", style = WrappedType.Big, color = WrappedSoft) }
    Spacer(Modifier.height(36.dp))
    val pulse by rememberInfiniteTransition(label = "souffle").animateFloat(0.4f, 1f, infiniteRepeatable(tween(1_100), androidx.compose.animation.core.RepeatMode.Reverse), label = "alpha")
    Reveal(1500) { Text("Touche pour continuer", style = Type.Body, color = Color.White, modifier = Modifier.graphicsLayer { alpha = pulse }) }
}

@Composable
private fun MinutesSlide(w: Wrapped) {
    Kicker(if (w.period.isYear) "En ${w.period.year}, tu as écouté" else "En ${w.period.short}, tu as écouté")
    Spacer(Modifier.height(10.dp))
    CountUp(w.minutes, WrappedType.Display.copy(fontSize = 72.sp))
    Reveal(700) { Text("minutes de musique", style = WrappedType.Mid, color = Color.White, textAlign = Centered) }
    Spacer(Modifier.height(22.dp))
    Reveal(2_100) { Text(WrappedStats.funFact(w.minutes), style = WrappedType.Lead, color = WrappedSoft, textAlign = Centered) }
    Spacer(Modifier.height(10.dp))
    Reveal(2_500) {
        Text(
            "${WrappedStats.plural(w.plays, "écoute")} · ${WrappedStats.plural(w.distinctTracks, "titre")} différent${if (w.distinctTracks > 1) "s" else ""}",
            style = Type.Body, color = WrappedSoft, textAlign = Centered,
        )
    }
}

@Composable
private fun TopArtistSlide(w: Wrapped) {
    val a = w.topArtists.first()
    Kicker(if (w.period.isYear) "Ton artiste de l'année" else "Ton artiste du mois")
    Spacer(Modifier.height(22.dp))
    Reveal(300) {
        Box(contentAlignment = Alignment.Center) {
            SpinningRing(236.dp, listOf(Color(0xFFFF9F43), Color(0xFFFF4FA3), Color(0xFFFFD93D)))
            Cover(a.cover, 200.dp, shape = CircleShape)
        }
    }
    Spacer(Modifier.height(24.dp))
    Reveal(900) { Text(a.name, style = WrappedType.Big, color = Color.White, textAlign = Centered, maxLines = 2, overflow = TextOverflow.Ellipsis) }
    Spacer(Modifier.height(8.dp))
    Reveal(1_300) { Text("${WrappedStats.plural(a.plays, "écoute")} · ${spaced(a.minutes)} min", style = WrappedType.Lead, color = WrappedSoft) }
}

@Composable
private fun ArtistsSlide(w: Wrapped) {
    Kicker("Ton top artistes")
    Spacer(Modifier.height(20.dp))
    w.topArtists.forEachIndexed { i, a ->
        Reveal(250 + i * 220, rise = 36.dp, modifier = Modifier.fillMaxWidth().padding(vertical = 7.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("${i + 1}", style = WrappedType.Big, color = if (i == 0) Color.White else WrappedSoft, modifier = Modifier.width(44.dp))
                Cover(a.cover, 56.dp, shape = CircleShape)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(a.name, style = Type.Title, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(WrappedStats.plural(a.plays, "écoute"), style = Type.Body, color = WrappedSoft)
                }
            }
        }
    }
}

@Composable
private fun TopTrackSlide(w: Wrapped) {
    val t = w.topTracks.first()
    Kicker("Le titre que tu n'as pas pu lâcher")
    Spacer(Modifier.height(22.dp))
    Reveal(300) { Cover(t.track.cover, 230.dp, shape = RoundedCornerShape(20.dp)) }
    Spacer(Modifier.height(22.dp))
    Reveal(800) { Text(t.track.title, style = WrappedType.Mid, color = Color.White, textAlign = Centered, maxLines = 2, overflow = TextOverflow.Ellipsis) }
    Reveal(1_000) { Text(t.track.artist, style = WrappedType.Lead, color = WrappedSoft, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    Spacer(Modifier.height(14.dp))
    Reveal(1_300) {
        Text(
            "${t.plays} fois", style = Type.Label, color = Color.Black,
            modifier = Modifier.clip(Radius.Pill).background(Color.White).padding(horizontal = 14.dp, vertical = 6.dp),
        )
    }
}

@Composable
private fun TracksSlide(w: Wrapped) {
    Kicker("Tes titres préférés")
    Spacer(Modifier.height(20.dp))
    w.topTracks.forEachIndexed { i, t ->
        Reveal(250 + i * 220, rise = 36.dp, modifier = Modifier.fillMaxWidth().padding(vertical = 7.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("${i + 1}", style = WrappedType.Big, color = if (i == 0) Color.White else WrappedSoft, modifier = Modifier.width(44.dp))
                Cover(t.track.cover, 56.dp, shape = RoundedCornerShape(10.dp))
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(t.track.title, style = Type.Title, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("${t.track.artist} · ${t.plays}×", style = Type.Body, color = WrappedSoft, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

@Composable
private fun HoursSlide(w: Wrapped) {
    Kicker("Tu écoutes surtout")
    Spacer(Modifier.height(8.dp))
    Reveal(300) { Text(WrappedStats.hourLabel(w.peakHour), style = WrappedType.Display, color = Color.White) }
    Reveal(550) { Text(WrappedStats.dayPart(w.peakHour).label, style = WrappedType.Mid, color = Color.White) }
    Spacer(Modifier.height(30.dp))
    BarChart(
        w.hours.map { it.toLong() }, highlight = w.peakHour, accent = Color(0xFFC86BFF), modifier = Modifier.fillMaxWidth(), height = 170.dp,
        labels = { if (it % 6 == 0) "${it}h" else null },
    )
}

@Composable
private fun DaysSlide(w: Wrapped) {
    Kicker("Ton jour favori")
    Spacer(Modifier.height(8.dp))
    Reveal(300) { Text(WrappedStats.dayName(w.peakWeekday).replaceFirstChar { it.uppercase() }, style = WrappedType.Display.copy(fontSize = 52.sp), color = Color.White) }
    Spacer(Modifier.height(26.dp))
    BarChart(
        w.weekdays.map { it.toLong() }, highlight = w.peakWeekday.value - 1, accent = Color(0xFFFFD93D), modifier = Modifier.fillMaxWidth(), height = 130.dp,
        labels = { "LMMJVSD"[it].toString() },
    )
    Spacer(Modifier.height(26.dp))
    Reveal(1_400) { Text("${WrappedStats.plural(w.activeDays, "jour")} d'écoute", style = WrappedType.Lead, color = Color.White, textAlign = Centered) }
    if (w.longestStreak >= 2) Reveal(1_650) { Text("Ta plus longue série : ${w.longestStreak} jours d'affilée", style = Type.Body, color = WrappedSoft, textAlign = Centered) }
    w.busiestDay?.let { d ->
        Reveal(1_900) {
            Text(
                "Record : le ${d.dayOfMonth} ${WrappedPeriod.MONTHS[d.monthValue - 1]}, ${spaced(w.busiestDayMinutes)} min",
                style = Type.Body, color = WrappedSoft, textAlign = Centered,
            )
        }
    }
}

@Composable
private fun DiscoverSlide(w: Wrapped) {
    Kicker("Ta curiosité t'a mené vers")
    Spacer(Modifier.height(10.dp))
    CountUp(w.newArtists.toLong(), WrappedType.Display.copy(fontSize = 84.sp))
    Reveal(700) { Text(if (w.newArtists > 1) "nouveaux artistes" else "nouvel artiste", style = WrappedType.Mid, color = Color.White) }
    Spacer(Modifier.height(18.dp))
    Reveal(1_900) { Text("sur ${w.distinctArtists} artistes écoutés ${if (w.period.isYear) "cette année" else "ce mois-ci"}", style = WrappedType.Lead, color = WrappedSoft, textAlign = Centered) }
}

@Composable
private fun MonthsSlide(w: Wrapped) {
    val best = w.monthlyMinutes.indices.maxByOrNull { w.monthlyMinutes[it] } ?: 0
    Kicker("Ton mois d'or")
    Spacer(Modifier.height(8.dp))
    Reveal(300) { Text(WrappedPeriod.MONTHS[best].replaceFirstChar { it.uppercase() }, style = WrappedType.Display.copy(fontSize = 52.sp), color = Color.White) }
    Reveal(600) { Text("${spaced(w.monthlyMinutes[best])} minutes", style = WrappedType.Lead, color = WrappedSoft) }
    Spacer(Modifier.height(26.dp))
    BarChart(
        w.monthlyMinutes, highlight = best, accent = Color(0xFF3EC5FF), modifier = Modifier.fillMaxWidth(), height = 150.dp,
        labels = { "JFMAMJJASOND"[it].toString() },
    )
}

@Composable
private fun PersonaSlide(w: Wrapped) {
    val p = w.persona
    Kicker("Ton profil d'auditeur")
    Spacer(Modifier.height(24.dp))
    val spin by rememberInfiniteTransition(label = "etoile").animateFloat(0f, 360f, infiniteRepeatable(tween(14_000, easing = LinearEasing)), label = "angle")
    Reveal(300) { Glyph(R.drawable.ic_sparkles_fill, Modifier.graphicsLayer { rotationZ = spin }, tint = Color.White, size = 72.dp) }
    Spacer(Modifier.height(20.dp))
    Reveal(800) { Text(p.title, style = WrappedType.Big, color = Color.White, textAlign = Centered) }
    Spacer(Modifier.height(12.dp))
    Reveal(1_200) { Text(p.tagline, style = WrappedType.Lead, color = WrappedSoft, textAlign = Centered) }
}

@Composable
private fun FinalSlide(w: Wrapped, onQuiz: () -> Unit, onShare: () -> Unit, onClose: () -> Unit) {
    val a = w.topArtists.first()
    Reveal(0, modifier = Modifier.fillMaxWidth()) {
        Column(
            Modifier.fillMaxWidth().clip(Radius.Panel).background(Color.Black.copy(alpha = 0.35f)).border(0.5.dp, Color.White.copy(alpha = 0.25f), Radius.Panel).padding(18.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text("Mon Wrapped · ${w.period.label}", style = Type.Label, color = WrappedSoft)
            Spacer(Modifier.height(12.dp))
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                Cover(a.cover, 64.dp, shape = CircleShape)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(a.name, style = Type.Title, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("Artiste n°1", style = Type.Body, color = WrappedSoft)
                }
            }
            Spacer(Modifier.height(12.dp))
            w.topTracks.take(3).forEachIndexed { i, t ->
                Text("${i + 1}  ${t.track.title}", style = Type.Body, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.fillMaxWidth().padding(vertical = 2.dp))
            }
            Spacer(Modifier.height(12.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text("${spaced(w.minutes)} min", style = Type.Label, color = Color.White)
                Text(w.persona.title, style = Type.Label, color = Color.White)
            }
        }
    }
    Spacer(Modifier.height(22.dp))
    Reveal(500, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            PrimaryButton("Défier mes amis", onShare, Modifier.fillMaxWidth(), icon = R.drawable.ic_share_line)
            GlassButton("Tester mon quiz", onQuiz, Modifier.fillMaxWidth(), icon = R.drawable.ic_sparkles_fill)
            GlassButton("Fermer", onClose, Modifier.fillMaxWidth(), tint = Ink.Secondary)
        }
    }
}
