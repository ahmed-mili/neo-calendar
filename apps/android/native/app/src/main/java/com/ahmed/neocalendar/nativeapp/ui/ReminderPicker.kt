package com.ahmed.neocalendar.nativeapp.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ahmed.neocalendar.core.preferences.MAX_REMINDER_MINUTES
import com.ahmed.neocalendar.core.preferences.REMINDER_CHOICES
import com.ahmed.neocalendar.core.reminders.ReminderUnit
import com.ahmed.neocalendar.core.reminders.reminderDelayLabel
import com.ahmed.neocalendar.core.reminders.reminderListLabel
import com.ahmed.neocalendar.nativeapp.ui.theme.NeoFonts

/*
 * Les rappels des réglages (toute l'application, ou un calendrier), sur le modèle de Notion Calendar :
 * « Ajoutés », chacun avec sa croix, puis « Ajouter un rappel » avec les délais restants et
 * « Personnalisé… », une page à part (nombre, unité, aperçu, « Ajouter »).
 *
 * Ajouter n'enlève jamais : l'ancien dialogue basculait la case du délai saisi, si bien que valider
 * « 10 minutes » alors qu'il était déjà coché le retirait sans un mot.
 */

/**
 * @param minutes les délais propres à ce réglage ; `null` = le calendrier suit celui de l'application.
 * @param inherited le réglage de l'application, pour un calendrier ; `null` pour celui de l'application.
 */
@Composable
fun ReminderDialog(
    title: String,
    minutes: List<Long>?,
    inherited: List<Long>?,
    onPick: (List<Long>?) -> Unit,
    onDismiss: () -> Unit,
) {
    var current by remember { mutableStateOf(minutes) }
    var custom by remember { mutableStateOf(false) }
    // Ce qui s'applique : le réglage propre, sinon celui hérité. Le modifier en fait un réglage propre.
    val shown = (current ?: inherited).orEmpty().sorted()
    val write = { next: List<Long>? -> current = next; onPick(next) }
    val add = { value: Long -> if (value !in shown) write((shown + value).sorted()) }

    BackHandler(enabled = custom) { custom = false }
    ChoiceCard(if (custom) "Personnalisé" else title, onDismiss, onBack = if (custom) ({ custom = false }) else null) {
        if (custom) {
            CustomReminderPanel(shown.map { it.toInt() }) { add(it.toLong()); custom = false }
            return@ChoiceCard
        }
        if (inherited != null) {
            ChoiceOption(
                "Réglage de l'application",
                reminderListLabel(inherited.map { it.toDouble() }),
                checked = current == null,
                muted = current != null,
            ) { write(null) }
        }
        PickerSection("Ajoutés")
        if (shown.isEmpty()) {
            UiText("Aucun rappel", color = Neo.TextFaint, size = 14.sp, modifier = Modifier.padding(horizontal = 10.dp, vertical = 10.dp))
        }
        for (value in shown) {
            AddedReminderRow(value) { write(shown - value) }
        }
        val remaining = REMINDER_CHOICES.filter { it > 0 && it !in shown }
        PickerSection("Ajouter un rappel")
        for (value in remaining) PickerRow(onClick = { add(value) }) { DelayLabel(value) }
        PickerRow(onClick = { custom = true }) {
            UiText("Personnalisé…", size = 14.sp, modifier = Modifier.weight(1f))
            Icon(NeoIcons.ChevronRight, null, tint = Neo.TextFaint, modifier = Modifier.size(16.dp))
        }
    }
}

/** Le titre discret d'une section du dialogue (« Ajoutés », « Ajouter un rappel »). */
@Composable
private fun PickerSection(text: String) {
    UiText(
        text,
        color = Neo.TextFaint,
        size = 12.sp,
        weight = FontWeight.SemiBold,
        modifier = Modifier.padding(start = 10.dp, end = 10.dp, top = 10.dp, bottom = 2.dp),
    )
}

@Composable
private fun PickerRow(onClick: (() -> Unit)?, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    val shape = RoundedCornerShape(6.dp)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 44.dp)
            .let { if (onClick != null) it.pressFill(shape, Neo.Hover, onClick = onClick) else it }
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

/** « 2 heures avant » : le délai en clair, « avant » en retrait, comme chez Notion. */
@Composable
private fun DelayLabel(minutes: Long, modifier: Modifier = Modifier) {
    // « 2 heures avant » / « 2 hours before » : le dernier mot est toujours « avant ».
    val full = reminderDelayLabel(minutes.toDouble())
    val delay = full.substringBeforeLast(' ')
    val before = full.substringAfterLast(' ')
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(color = Neo.Text)) { append(delay) }
            withStyle(SpanStyle(color = Neo.TextFaint)) { append(" $before") }
        },
        modifier,
        fontSize = 14.sp,
        fontFamily = NeoFonts.inter,
    )
}

@Composable
private fun AddedReminderRow(minutes: Long, onRemove: () -> Unit) {
    PickerRow(onClick = null) {
        DelayLabel(minutes, Modifier.weight(1f))
        Box(
            Modifier.size(36.dp).pressFill(RoundedCornerShape(8.dp), Neo.Hover, onClick = onRemove),
            contentAlignment = Alignment.Center,
        ) { Icon(NeoIcons.Close, "Retirer le rappel", tint = Neo.TextFaint, modifier = Modifier.size(15.dp)) }
    }
}

/**
 * La page « Personnalisé » : le nombre, sélectionné d'entrée pour qu'une frappe le remplace, l'unité, l'aperçu du délai,
 * et « Ajouter », éteint tant que le délai est vide, déjà là ou au-delà de quatre semaines.
 */
@Composable
internal fun CustomReminderPanel(chosen: List<Int>, onAdd: (Int) -> Unit) {
    var field by remember { mutableStateOf(TextFieldValue("10", TextRange(0, 2))) }
    var unit by remember { mutableStateOf(ReminderUnit.Minutes) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }

    val amount = field.text.toIntOrNull()?.takeIf { it >= 1 }
    val minutes = amount?.let { it.toLong() * unit.minutes }
    val message = when {
        minutes == null -> "Entrez un nombre"
        minutes > MAX_REMINDER_MINUTES -> "Quatre semaines au plus"
        minutes.toInt() in chosen -> "Ce rappel est déjà ajouté"
        else -> null
    }
    val ready = minutes != null && message == null
    val submit = { if (ready) onAdd(minutes!!.toInt()) }

    Column(Modifier.padding(start = 10.dp, end = 10.dp, top = 4.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val shape = RoundedCornerShape(10.dp)
            BasicTextField(
                field,
                { next -> field = next.copy(text = next.text.filter(Char::isDigit).take(5)) },
                singleLine = true,
                textStyle = TextStyle(color = Neo.Text, fontSize = 18.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, fontFamily = NeoFonts.inter),
                cursorBrush = SolidColor(Neo.Accent),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { submit() }),
                decorationBox = { inner -> Box(Modifier.fillMaxWidth().padding(horizontal = 8.dp), contentAlignment = Alignment.Center) { inner() } },
                modifier = Modifier
                    .width(72.dp)
                    .height(44.dp)
                    .clip(shape)
                    .background(Neo.InputFill)
                    .border(1.dp, Neo.Accent, shape)
                    .focusRequester(focus)
                    .padding(vertical = 10.dp),
            )
            UnitSegments(unit, Modifier.weight(1f)) { unit = it }
        }
        if (message == null && minutes != null) {
            DelayLabel(minutes, Modifier.padding(horizontal = 2.dp))
        } else {
            UiText(message ?: "", color = Neo.TextSecondary, size = 13.sp, modifier = Modifier.padding(horizontal = 2.dp))
        }
        Box(
            Modifier
                .fillMaxWidth()
                .height(42.dp)
                .alpha(if (ready) 1f else 0.4f)
                .clip(RoundedCornerShape(10.dp))
                .background(Neo.Accent)
                .let { if (ready) it.pressFill(RoundedCornerShape(10.dp), Neo.Accent, onClick = submit) else it },
            contentAlignment = Alignment.Center,
        ) { UiText("Ajouter", color = Neo.OnAccent, size = 14.sp, weight = FontWeight.SemiBold) }
    }
}

/** Minutes, heures, jours : un seul contrôle segmenté, l'unité choisie pleine. */
@Composable
private fun UnitSegments(unit: ReminderUnit, modifier: Modifier, onPick: (ReminderUnit) -> Unit) {
    val outer = RoundedCornerShape(10.dp)
    Row(
        modifier.height(44.dp).clip(outer).background(Neo.InputFill).border(1.dp, Neo.InputBorder, outer).padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        for ((choice, label) in listOf(ReminderUnit.Minutes to "minutes", ReminderUnit.Hours to "heures", ReminderUnit.Days to "jours")) {
            val on = unit == choice
            val shape = RoundedCornerShape(7.dp)
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(shape)
                    .background(if (on) Neo.Accent else androidx.compose.ui.graphics.Color.Transparent)
                    .pressFill(shape, if (on) Neo.Accent else Neo.Hover) { onPick(choice) },
                contentAlignment = Alignment.Center,
            ) { UiText(label, color = if (on) Neo.OnAccent else Neo.Text, size = 13.sp, weight = if (on) FontWeight.SemiBold else null, maxLines = 1) }
        }
    }
}
