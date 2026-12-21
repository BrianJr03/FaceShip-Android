package jr.brian.faceship.deck

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import jr.brian.faceship.R
import jr.brian.faceship.browse.DeckKeyboard
import jr.brian.faceship.loadouts.LoadoutName
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private val StopEditingKeys = setOf(Key.DirectionUp, Key.DirectionDown, Key.Back, Key.ButtonB, Key.Escape)

/**
 * A loadout name: the field and Cancel, then the deck's own keyboard, whose wide key fires
 * [onConfirm] with the cleaned name (a blank name does nothing). The text lives here, kept across
 * rotation, keyed by [editorKey] so another editor starts from its own [initial] name. The deck
 * never takes input focus, so touch types on the deck keyboard; where the window does take focus
 * (one screen), A on the field opens the system keyboard instead, and the field takes focus when
 * the editor opens. A [notice] (such as a name already taken) shows between the field and keys.
 */
@Composable
fun LoadoutNameEditor(
    editorKey: String,
    initial: String,
    onConfirm: (String) -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
    notice: String? = null,
) {
    var text by rememberSaveable(editorKey) { mutableStateOf(initial) }
    val fieldFocus = remember { FocusRequester() }
    if (LocalDeckGamepad.current) {
        LaunchedEffect(editorKey) {
            withFrameNanos { }
            runCatching { fieldFocus.requestFocus() }
        }
    }
    val confirm = { LoadoutName.clean(text).takeIf { it.isNotEmpty() }?.let(onConfirm) }
    fun type(next: String) {
        text = next.take(LoadoutName.MAX_LENGTH)
    }
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LoadoutNameField(
                value = text,
                onValueChange = ::type,
                onDone = { confirm() },
                outer = fieldFocus,
                modifier = Modifier.weight(1f),
            )
            FsButton(
                text = stringResource(R.string.loadout_cancel),
                onClick = onCancel,
                style = FsButtonStyle.Secondary,
                modifier = Modifier.bringIntoViewOnFocus(),
            )
        }
        notice?.let {
            Text(text = it, style = FsTheme.typography.label, color = FsTheme.colors.warning)
        }
        DeckKeyboard(
            onType = { type(text + it) },
            onDelete = { text = text.dropLast(1) },
            onClear = { text = "" },
            onSearch = { confirm() },
            actionLabel = stringResource(R.string.loadout_save),
        )
    }
}

/**
 * Works like a button on the gamepad: focus lands on it without entering it, A (or a tap) starts
 * editing, and D-pad up/down, B or Back stop editing.
 */
@Composable
private fun LoadoutNameField(
    value: String,
    onValueChange: (String) -> Unit,
    onDone: () -> Unit,
    outer: FocusRequester,
    modifier: Modifier = Modifier,
) {
    var editing by remember { mutableStateOf(false) }
    var fieldHadFocus by remember { mutableStateOf(false) }
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val field = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.medium
    fun stopEditing() {
        editing = false
        keyboard?.hide()
        runCatching { outer.requestFocus() }
    }
    LaunchedEffect(editing) {
        if (editing) {
            runCatching { field.requestFocus() }
            keyboard?.show()
        }
    }
    BackHandler(enabled = editing) { stopEditing() }
    Box(
        modifier = modifier
            .heightIn(min = FsTheme.focus.minTarget)
            .bringIntoViewOnFocus()
            .fsFocusIndication(source, shape, FsTheme.focus.scaleRow)
            .clip(shape)
            .background(colors.surfaceHigh)
            .border(FsTheme.focus.borderWidth, if (focused || editing) colors.accent else colors.border, shape)
            .focusRequester(outer)
            .focusControl(onActivate = { editing = true }, interactionSource = source)
            .padding(horizontal = FsTheme.spacing.lg, vertical = FsTheme.spacing.md),
        contentAlignment = Alignment.CenterStart,
    ) {
        if (value.isEmpty()) {
            Text(text = stringResource(R.string.loadout_name_hint), style = FsTheme.typography.body, color = colors.textTertiary)
        }
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = true,
            textStyle = FsTheme.typography.body.copy(color = colors.textPrimary),
            cursorBrush = SolidColor(colors.accent),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Words, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = {
                stopEditing()
                onDone()
            }),
            modifier = Modifier
                .fillMaxWidth()
                .focusRequester(field)
                // Reachable only while editing, so the D-pad never gets stuck moving the cursor.
                .focusProperties { canFocus = editing }
                .onFocusChanged {
                    if (fieldHadFocus && !it.isFocused) editing = false
                    fieldHadFocus = it.isFocused
                }
                .onPreviewKeyEvent { event ->
                    if (event.key !in StopEditingKeys) return@onPreviewKeyEvent false
                    if (event.type == KeyEventType.KeyUp) stopEditing()
                    true
                },
        )
        if (!editing) {
            Box(
                Modifier
                    .matchParentSize()
                    .focusProperties { canFocus = false }
                    .clickable(interactionSource = source, indication = null) { editing = true },
            )
        }
    }
}

@FsPreviews
@Composable
private fun LoadoutNameEditorPreview() {
    FsTheme {
        LoadoutNameEditor(
            editorKey = "preview",
            initial = stringResource(R.string.preview_loadout_name),
            onConfirm = {},
            onCancel = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}
