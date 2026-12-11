package fr.lulu.unison.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fr.lulu.unison.R
import fr.lulu.unison.ui.AppViewModel
import fr.lulu.unison.ui.LocalBottomInset
import fr.lulu.unison.ui.LocalNav
import fr.lulu.unison.ui.LocalReduceMotion
import fr.lulu.unison.ui.components.GlassButton
import fr.lulu.unison.ui.components.Glyph
import fr.lulu.unison.ui.components.IconBtn
import fr.lulu.unison.ui.components.Notice
import fr.lulu.unison.ui.components.PrimaryButton
import fr.lulu.unison.ui.components.TopBar
import fr.lulu.unison.ui.components.pressable
import fr.lulu.unison.ui.theme.Ink
import fr.lulu.unison.ui.theme.Radius
import fr.lulu.unison.ui.theme.Type
import fr.lulu.unison.wrapped.WrappedCard
import fr.lulu.unison.wrapped.WrappedPeriod
import fr.lulu.unison.wrapped.WrappedQuiz
import fr.lulu.unison.wrapped.WrappedShare
import kotlin.random.Random

private val Right = Color(0xFF22C55E)
private val Wrong = Color(0xFFEF4444)

private enum class Stage { Intro, Playing, Result }

/**
 * Le quiz d'un Wrapped : celui d'un ami reçu par lien, ou le sien. [data] est la partie « d= » du lien
 * (voir [WrappedShare]) : tout vient de là, et la page se reconstruit seule après la mort du processus.
 */
@Composable
fun WrappedQuizScreen(data: String, vm: AppViewModel) {
    val nav = LocalNav.current
    val card = remember(data) { WrappedShare.decode(data) }
    if (card == null) {
        Column(Modifier.fillMaxSize().statusBarsPadding()) {
            TopBar("Quiz Wrapped", onBack = nav.back)
            Notice("Lien illisible", detail = "Ce quiz est abîmé, ou il vient d'une version d'Unison trop récente. Demande à ton ami de le renvoyer.", icon = R.drawable.ic_link_line)
        }
        return
    }
    Quiz(card, onClose = nav.back)
}

@Composable
private fun Quiz(card: WrappedCard, onClose: () -> Unit) {
    val reduce = LocalReduceMotion.current
    val haptics = LocalHapticFeedback.current
    val seed = rememberSaveable { Random.nextLong() }
    var round by rememberSaveable { mutableStateOf(0) }
    val questions = remember(card, seed, round) { WrappedQuiz.build(card, Random(seed + round)) }
    var stage by rememberSaveable { mutableStateOf(Stage.Intro) }
    var index by rememberSaveable { mutableStateOf(0) }
    // Réponse choisie et question où elle l'a été : la page qui s'efface garde ses couleurs pendant la transition.
    var picked by rememberSaveable { mutableStateOf(-1) }
    var pickedAt by rememberSaveable { mutableStateOf(-1) }
    var score by rememberSaveable { mutableStateOf(0) }

    Box(Modifier.fillMaxSize()) {
        AuroraBackground(WrappedPalette.Quiz)
        when (stage) {
            Stage.Intro -> Sparkles(Modifier.fillMaxSize(), seed = 11)
            Stage.Result -> if (score * 2 >= questions.size) Confetti()
            Stage.Playing -> Unit
        }
        Column(Modifier.fillMaxSize().statusBarsPadding().padding(horizontal = 24.dp).padding(bottom = LocalBottomInset.current + 12.dp)) {
            Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("QUIZ WRAPPED", style = Type.Caption, color = Color.White.copy(alpha = 0.75f), modifier = Modifier.weight(1f))
                IconBtn(R.drawable.ic_close_line, "Fermer", onClose, tint = Color.White)
            }
            AnimatedContent(
                targetState = stage to index,
                modifier = Modifier.weight(1f).fillMaxWidth(),
                transitionSpec = {
                    if (reduce) EnterTransition.None togetherWith ExitTransition.None
                    else (fadeIn(tween(320)) + slideInHorizontally(tween(380)) { it / 5 }) togetherWith
                        (fadeOut(tween(180)) + slideOutHorizontally(tween(260)) { -it / 5 })
                },
                label = "quiz",
            ) { (s, i) ->
                when (s) {
                    Stage.Intro -> IntroPage(card, questions.size) { stage = Stage.Playing }
                    Stage.Playing -> {
                        val q = questions[i.coerceIn(0, questions.lastIndex)]
                        QuestionPage(
                            q, i, questions.size, if (pickedAt == i) picked else -1,
                            onPick = { choice ->
                                if (pickedAt != i) {
                                    picked = choice
                                    pickedAt = i
                                    val good = choice == q.answer
                                    if (good) score++
                                    haptics.performHapticFeedback(if (good) HapticFeedbackType.Confirm else HapticFeedbackType.Reject)
                                }
                            },
                            onNext = {
                                if (i + 1 >= questions.size) stage = Stage.Result else index = i + 1
                            },
                        )
                    }
                    Stage.Result -> ResultPage(
                        card, score, questions.size,
                        onReplay = { round++; index = 0; picked = -1; pickedAt = -1; score = 0; stage = Stage.Playing },
                        onClose = onClose,
                    )
                }
            }
        }
    }
}

@Composable
private fun IntroPage(card: WrappedCard, count: Int, onStart: () -> Unit) {
    val label = WrappedPeriod.parse(card.period)?.label.orEmpty()
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Reveal(0) { Text("Le quiz Wrapped de", style = WrappedType.Lead, color = WrappedSoft) }
        Spacer(Modifier.height(8.dp))
        Reveal(250) { Text(card.name, style = WrappedType.Display.copy(fontSize = 52.sp), color = Color.White, textAlign = TextAlign.Center, maxLines = 2) }
        Spacer(Modifier.height(8.dp))
        Reveal(550) { Text(label, style = WrappedType.Mid, color = Color.White) }
        Spacer(Modifier.height(18.dp))
        Reveal(900) {
            Text(
                "$count questions pour savoir si tu connais vraiment ses goûts.",
                style = WrappedType.Lead, color = WrappedSoft, textAlign = TextAlign.Center,
            )
        }
        Spacer(Modifier.height(34.dp))
        Reveal(1_300, modifier = Modifier.fillMaxWidth()) { PrimaryButton("C'est parti", onStart, Modifier.fillMaxWidth()) }
    }
}

@Composable
private fun QuestionPage(
    q: fr.lulu.unison.wrapped.QuizQuestion,
    index: Int,
    count: Int,
    picked: Int,
    onPick: (Int) -> Unit,
    onNext: () -> Unit,
) {
    val answered = picked >= 0
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        Text("Question ${index + 1} sur $count", style = Type.Label, color = WrappedSoft)
        Spacer(Modifier.height(8.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            repeat(count) { k ->
                Box(Modifier.weight(1f).height(4.dp).clip(Radius.Pill).background(if (k <= index) Color.White else Color.White.copy(alpha = 0.25f)))
            }
        }
        Spacer(Modifier.height(26.dp))
        Reveal(0, rise = 18.dp, modifier = Modifier.fillMaxWidth()) { Text(q.text, style = WrappedType.Mid, color = Color.White) }
        Spacer(Modifier.height(24.dp))
        q.options.forEachIndexed { i, option ->
            Reveal(150 + i * 90, rise = 22.dp, modifier = Modifier.fillMaxWidth().padding(vertical = 5.dp)) {
                QuizOption(
                    option,
                    when {
                        !answered -> OptionState.Idle
                        i == q.answer -> OptionState.Right
                        i == picked -> OptionState.Wrong
                        else -> OptionState.Dim
                    },
                ) { onPick(i) }
            }
        }
        if (answered) {
            Spacer(Modifier.height(14.dp))
            Reveal(0, rise = 14.dp, modifier = Modifier.fillMaxWidth()) {
                Text(
                    (if (picked == q.answer) "Bien joué ! " else "Raté. ") + q.detail,
                    style = WrappedType.Lead, color = Color.White,
                )
            }
            Spacer(Modifier.height(16.dp))
            Reveal(150, modifier = Modifier.fillMaxWidth()) {
                PrimaryButton(if (index + 1 >= count) "Voir mon score" else "Suivante", onNext, Modifier.fillMaxWidth())
            }
        }
    }
}

private enum class OptionState { Idle, Right, Wrong, Dim }

/** Une réponse : elle verdit en rebondissant si c'est la bonne, rougit en tremblant si c'est une erreur. */
@Composable
private fun QuizOption(text: String, state: OptionState, onClick: () -> Unit) {
    val reduce = LocalReduceMotion.current
    val shake = remember { Animatable(0f) }
    val pop = remember { Animatable(1f) }
    LaunchedEffect(state) {
        if (reduce) return@LaunchedEffect
        when (state) {
            OptionState.Wrong -> {
                for (x in floatArrayOf(-14f, 12f, -9f, 6f, 0f)) shake.animateTo(x, tween(55))
            }
            OptionState.Right -> {
                pop.animateTo(1.05f, spring(dampingRatio = 0.35f, stiffness = Spring.StiffnessMedium))
                pop.animateTo(1f, spring(dampingRatio = 0.5f))
            }
            else -> Unit
        }
    }
    val fill = when (state) {
        OptionState.Idle -> Color.White.copy(alpha = 0.14f)
        OptionState.Right -> Right.copy(alpha = 0.85f)
        OptionState.Wrong -> Wrong.copy(alpha = 0.85f)
        OptionState.Dim -> Color.White.copy(alpha = 0.06f)
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 58.dp)
            .graphicsLayer { translationX = shake.value * density; scaleX = pop.value; scaleY = pop.value }
            .clip(Radius.Item).background(fill)
            .pressable(enabled = state == OptionState.Idle, scale = 0.98f, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, style = Type.Row, color = if (state == OptionState.Dim) Color.White.copy(alpha = 0.5f) else Color.White, modifier = Modifier.weight(1f))
        when (state) {
            OptionState.Right -> Glyph(R.drawable.ic_check_line, tint = Color.White, size = 22.dp)
            OptionState.Wrong -> Glyph(R.drawable.ic_close_line, tint = Color.White, size = 22.dp)
            else -> Unit
        }
    }
}

@Composable
private fun ResultPage(card: WrappedCard, score: Int, total: Int, onReplay: () -> Unit, onClose: () -> Unit) {
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Reveal(0) { Text("Ton score", style = WrappedType.Lead, color = WrappedSoft) }
        Spacer(Modifier.height(6.dp))
        Row(verticalAlignment = Alignment.Bottom) {
            CountUp(score.toLong(), WrappedType.Display.copy(fontSize = 96.sp), delayMs = 300, durationMs = 900)
            Spacer(Modifier.width(6.dp))
            Reveal(500) { Text("/ $total", style = WrappedType.Big, color = WrappedSoft, modifier = Modifier.padding(bottom = 12.dp)) }
        }
        Spacer(Modifier.height(14.dp))
        Reveal(1_200) { Text(WrappedQuiz.verdict(score, total), style = WrappedType.Lead, color = Color.White, textAlign = TextAlign.Center) }
        Spacer(Modifier.height(6.dp))
        Reveal(1_400) { Text("Quiz Wrapped de ${card.name}", style = Type.Body, color = WrappedSoft) }
        Spacer(Modifier.height(32.dp))
        Reveal(1_700, modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                PrimaryButton("Rejouer", onReplay, Modifier.fillMaxWidth(), icon = R.drawable.ic_refresh_line)
                GlassButton("Terminer", onClose, Modifier.fillMaxWidth(), tint = Ink.Secondary)
            }
        }
    }
}
