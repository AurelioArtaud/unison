package fr.lulu.unison.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fr.lulu.unison.ui.LocalReduceMotion
import fr.lulu.unison.ui.theme.Montserrat
import fr.lulu.unison.ui.theme.Type
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.sin
import kotlin.random.Random

private const val TAU = (2 * PI).toFloat()

/**
 * Fond du Wrapped : un dégradé et trois halos de couleur qui dérivent lentement. Les couleurs changent en
 * fondu d'une page à l'autre. Immobile avec « Réduire les animations ».
 */
@Composable
fun AuroraBackground(colors: List<Color>, modifier: Modifier = Modifier) {
    val reduce = LocalReduceMotion.current
    val phase by rememberInfiniteTransition(label = "aurore").animateFloat(
        0f, 1f, infiniteRepeatable(tween(16_000, easing = LinearEasing)), label = "phase",
    )
    val top by animateColorAsState(colors[0], tween(700), label = "haut")
    val bottom by animateColorAsState(colors[1], tween(700), label = "bas")
    val glow by animateColorAsState(colors[2], tween(700), label = "halo")
    Canvas(modifier.fillMaxSize()) {
        drawRect(Brush.verticalGradient(listOf(top, bottom)))
        val p = if (reduce) 0.3f * TAU else phase * TAU
        val radius = size.maxDimension * 0.55f
        for (k in 0 until 3) {
            val center = Offset(
                size.width * (0.5f + 0.38f * cos(p + k * 2.1f)),
                size.height * (0.32f + 0.22f * k + 0.12f * sin(p + k * 1.3f)),
            )
            val tint = if (k == 1) top else glow
            drawCircle(Brush.radialGradient(listOf(tint.copy(alpha = 0.5f), Color.Transparent), center, radius), radius, center)
        }
    }
}

private class Dot(val x: Float, val y: Float, val size: Float, val speed: Int, val twinkle: Float)

/** Petites lumières qui montent doucement et scintillent. */
@Composable
fun Sparkles(modifier: Modifier = Modifier, color: Color = Color.White, count: Int = 30, seed: Int = 7) {
    if (LocalReduceMotion.current) return
    val phase by rememberInfiniteTransition(label = "etincelles").animateFloat(
        0f, 1f, infiniteRepeatable(tween(24_000, easing = LinearEasing)), label = "phase",
    )
    val dots = remember(seed, count) {
        val r = Random(seed)
        List(count) { Dot(r.nextFloat(), r.nextFloat(), 1.5f + r.nextFloat() * 3.5f, 1 + r.nextInt(3), r.nextFloat()) }
    }
    Canvas(modifier.fillMaxSize()) {
        for (d in dots) {
            val y = (((d.y - phase * d.speed) % 1f) + 1f) % 1f
            val alpha = 0.2f + 0.7f * abs(sin(phase * TAU * 3f + d.twinkle * TAU))
            drawCircle(color.copy(alpha = alpha), d.size.dp.toPx(), Offset(d.x * size.width, y * size.height))
        }
    }
}

private class Piece(val x: Float, val y: Float, val w: Float, val h: Float, val color: Color, val spin: Int, val fall: Int, val sway: Float)

private val ConfettiColors = listOf(
    Color(0xFFFF4FA3), Color(0xFFFFD93D), Color(0xFF4CD9A0), Color(0xFF3EC5FF), Color(0xFFC86BFF), Color(0xFFFF9F43),
)

/** Pluie de confettis, en boucle. */
@Composable
fun Confetti(modifier: Modifier = Modifier, count: Int = 46, seed: Int = 3) {
    if (LocalReduceMotion.current) return
    val phase by rememberInfiniteTransition(label = "confettis").animateFloat(
        0f, 1f, infiniteRepeatable(tween(9_000, easing = LinearEasing)), label = "phase",
    )
    val pieces = remember(seed, count) {
        val r = Random(seed)
        List(count) {
            Piece(r.nextFloat(), r.nextFloat(), 6f + r.nextFloat() * 6f, 10f + r.nextFloat() * 8f, ConfettiColors[r.nextInt(ConfettiColors.size)], 1 + r.nextInt(4), 1 + r.nextInt(2), r.nextFloat())
        }
    }
    Canvas(modifier.fillMaxSize()) {
        for (c in pieces) {
            val y = (c.y + phase * c.fall) % 1f
            val x = c.x * size.width + sin(phase * TAU * c.fall + c.sway * TAU) * 18.dp.toPx()
            val at = Offset(x, y * (size.height + 40.dp.toPx()) - 20.dp.toPx())
            rotate(phase * 360f * c.spin + c.sway * 360f, pivot = at) {
                drawRect(c.color, topLeft = at, size = Size(c.w.dp.toPx(), c.h.dp.toPx()))
            }
        }
    }
}

/** Apparition d'un élément : il monte, grossit et se fond en ressort, après [delayMs]. Immédiat sans animations. */
@Composable
fun Reveal(delayMs: Int, modifier: Modifier = Modifier, rise: Dp = 28.dp, content: @Composable () -> Unit) {
    val reduce = LocalReduceMotion.current
    val progress = remember { Animatable(if (reduce) 1f else 0f) }
    LaunchedEffect(Unit) {
        if (!reduce) {
            delay(delayMs.toLong())
            progress.animateTo(1f, spring(dampingRatio = 0.72f, stiffness = Spring.StiffnessLow))
        }
    }
    Box(
        modifier.graphicsLayer {
            val p = progress.value
            alpha = p.coerceIn(0f, 1f)
            translationY = (1f - p) * rise.toPx()
            val s = 0.9f + 0.1f * p
            scaleX = s; scaleY = s
        },
    ) { content() }
}

/** Nombre qui défile de zéro à [target]. */
@Composable
fun CountUp(
    target: Long,
    style: TextStyle,
    modifier: Modifier = Modifier,
    color: Color = Color.White,
    delayMs: Int = 400,
    durationMs: Int = 1_800,
) {
    val reduce = LocalReduceMotion.current
    val progress = remember { Animatable(if (reduce) 1f else 0f) }
    LaunchedEffect(target) {
        if (!reduce) {
            progress.snapTo(0f)
            delay(delayMs.toLong())
            progress.animateTo(1f, tween(durationMs, easing = FastOutSlowInEasing))
        }
    }
    Text(spaced((target * progress.value).toLong()), style = style, color = color, modifier = modifier, textAlign = TextAlign.Center, maxLines = 1)
}

/** 12 345 avec une espace insécable. */
fun spaced(n: Long): String = "%,d".format(java.util.Locale.FRANCE, n).replace(' ', ' ')

/** Anneau dégradé qui tourne autour d'une pochette. */
@Composable
fun SpinningRing(size: Dp, colors: List<Color>, modifier: Modifier = Modifier) {
    val reduce = LocalReduceMotion.current
    val angle by rememberInfiniteTransition(label = "anneau").animateFloat(
        0f, 360f, infiniteRepeatable(tween(6_000, easing = LinearEasing)), label = "angle",
    )
    Canvas(modifier.size(size)) {
        val stroke = 6.dp.toPx()
        rotate(if (reduce) 0f else angle) {
            drawArc(
                brush = Brush.sweepGradient(colors + colors.first()),
                startAngle = 0f, sweepAngle = 360f, useCenter = false,
                topLeft = Offset(stroke / 2, stroke / 2), size = Size(this.size.width - stroke, this.size.height - stroke),
                style = Stroke(stroke, cap = StrokeCap.Round),
            )
        }
    }
}

/**
 * Histogramme : les barres poussent l'une après l'autre. [highlight] est la barre mise en avant ;
 * [labels] donne l'étiquette sous chaque barre (ou rien).
 */
@Composable
fun BarChart(
    values: List<Long>,
    highlight: Int,
    modifier: Modifier = Modifier,
    height: Dp = 150.dp,
    accent: Color = Color.White,
    labels: (Int) -> String? = { null },
) {
    val reduce = LocalReduceMotion.current
    val bars = remember(values.size) { List(values.size) { Animatable(if (reduce) 1f else 0f) } }
    LaunchedEffect(values) {
        if (!reduce) {
            delay(500)
            bars.forEachIndexed { i, a -> launch { delay(i * 35L); a.animateTo(1f, spring(dampingRatio = 0.6f, stiffness = Spring.StiffnessLow)) } }
        }
    }
    val max = (values.maxOrNull() ?: 0L).coerceAtLeast(1)
    Column(modifier) {
        Row(Modifier.fillMaxWidth().height(height), horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.Bottom) {
            values.forEachIndexed { i, v ->
                val fraction = (v.toFloat() / max).coerceAtLeast(0.03f)
                Box(
                    Modifier.weight(1f).fillMaxSize().graphicsLayer {
                        scaleY = (fraction * bars[i].value).coerceAtLeast(0.01f)
                        transformOrigin = TransformOrigin(0.5f, 1f)
                    }.clip(RoundedCornerShape(topStart = 6.dp, topEnd = 6.dp))
                        .background(if (i == highlight) accent else Color.White.copy(alpha = 0.28f)),
                )
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            values.indices.forEach { i ->
                Text(
                    labels(i).orEmpty(), style = Type.Caption, color = if (i == highlight) Color.White else Color.White.copy(alpha = 0.6f),
                    modifier = Modifier.weight(1f), textAlign = TextAlign.Center, maxLines = 1, softWrap = false,
                )
            }
        }
    }
}

/** Couleurs de fond des pages du Wrapped : haut, bas, halo. */
object WrappedPalette {
    val Intro = listOf(Color(0xFF2A0F6B), Color(0xFF080818), Color(0xFFFF4FA3))
    val Minutes = listOf(Color(0xFF0F3D6B), Color(0xFF06101F), Color(0xFF3EC5FF))
    val Artist = listOf(Color(0xFF6B0F3A), Color(0xFF180510), Color(0xFFFF9F43))
    val Tracks = listOf(Color(0xFF0F5A4A), Color(0xFF04140F), Color(0xFF4CD9A0))
    val Hours = listOf(Color(0xFF1F1B6B), Color(0xFF05051A), Color(0xFFC86BFF))
    val Days = listOf(Color(0xFF6B4A0F), Color(0xFF160E04), Color(0xFFFFD93D))
    val Discover = listOf(Color(0xFF5A0F6B), Color(0xFF12041A), Color(0xFF3EC5FF))
    val Persona = listOf(Color(0xFF6B1F0F), Color(0xFF180804), Color(0xFFFF4FA3))
    val Final = listOf(Color(0xFF3A0F6B), Color(0xFF0A0418), Color(0xFF4CD9A0))
    val Quiz = listOf(Color(0xFF1A1A6B), Color(0xFF060618), Color(0xFFFF4FA3))
}

/** Gros texte des pages du Wrapped. */
object WrappedType {
    private val Base = Type.Hero.copy(fontFamily = Montserrat)
    val Display = Base.copy(fontSize = 64.sp, lineHeight = 68.sp, fontWeight = FontWeight(800))
    val Big = Base.copy(fontSize = 40.sp, lineHeight = 46.sp, fontWeight = FontWeight(800))
    val Mid = Base.copy(fontSize = 26.sp, lineHeight = 32.sp, fontWeight = FontWeight(700))
    val Lead = Type.Title.copy(fontSize = 18.sp, lineHeight = 24.sp)
}

/** Teinte des textes secondaires sur les fonds colorés. */
val WrappedSoft = Color.White.copy(alpha = 0.72f)
