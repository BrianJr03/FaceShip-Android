package jr.brian.faceship.browse

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.runtime.setValue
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsIconButton
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private val StopEditingKeys = setOf(Key.DirectionUp, Key.DirectionDown, Key.Back, Key.ButtonB, Key.Escape)

/**
 * A search field that works like a button on the gamepad: D-pad focus lands on it without entering
 * it, A (or a tap) starts editing and opens the keyboard, and D-pad up/down, B or Back stop
 * editing and give focus back to the field. The keyboard's search key fires [onSearch]. While
 * there is text, a clear button beside it fires [onClear] and hands focus back to the field.
 */
@Composable
fun GamepadSearchField(
    value: String,
    onValueChange: (String) -> Unit,
    onSearch: () -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier,
    focusRequester: FocusRequester = remember { FocusRequester() },
) {
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SearchBox(
            value = value,
            onValueChange = onValueChange,
            onSearch = onSearch,
            focusRequester = focusRequester,
            modifier = Modifier.weight(1f),
        )
        if (value.isNotEmpty()) {
            FsIconButton(
                icon = painterResource(R.drawable.ic_clear),
                contentDescription = stringResource(R.string.browse_clear_search),
                onClick = {
                    onClear()
                    runCatching { focusRequester.requestFocus() }
                },
            )
        }
    }
}

@Composable
private fun SearchBox(
    value: String,
    onValueChange: (String) -> Unit,
    onSearch: () -> Unit,
    focusRequester: FocusRequester,
    modifier: Modifier = Modifier,
) {
    var editing by remember { mutableStateOf(false) }
    var fieldHadFocus by remember { mutableStateOf(false) }
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val fieldRequester = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.medium
    val active = focused || editing
    fun stopEditing() {
        editing = false
        keyboard?.hide()
        runCatching { focusRequester.requestFocus() }
    }
    LaunchedEffect(editing) {
        if (editing) {
            runCatching { fieldRequester.requestFocus() }
            keyboard?.show()
        }
    }
    BackHandler(enabled = editing) { stopEditing() }
    Box(
        modifier = modifier
            .heightIn(min = FsTheme.focus.minTarget)
            .fsFocusIndication(source, shape, FsTheme.focus.scaleRow)
            .clip(shape)
            .background(colors.surfaceHigh)
            .border(FsTheme.focus.borderWidth, if (active) colors.accent else colors.border, shape)
            .focusRequester(focusRequester)
            .focusControl(onActivate = { editing = true }, interactionSource = source)
            .padding(horizontal = FsTheme.spacing.lg, vertical = FsTheme.spacing.md),
        contentAlignment = Alignment.CenterStart,
    ) {
        if (value.isEmpty()) {
            Text(
                text = stringResource(R.string.browse_search_hint),
                style = FsTheme.typography.body,
                color = colors.textTertiary,
            )
        }
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = true,
            textStyle = FsTheme.typography.body.copy(color = colors.textPrimary),
            cursorBrush = SolidColor(colors.accent),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = {
                stopEditing()
                onSearch()
            }),
            modifier = Modifier
                .fillMaxWidth()
                .focusRequester(fieldRequester)
                .bringIntoViewOnFocus()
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
private fun GamepadSearchFieldFilledPreview() {
    FsTheme {
        Box(Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            GamepadSearchField(
                value = stringResource(R.string.preview_gb_query),
                onValueChange = {},
                onSearch = {},
                onClear = {},
            )
        }
    }
}

@FsPreviews
@Composable
private fun GamepadSearchFieldPreview() {
    FsTheme {
        Box(Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            GamepadSearchField(value = "", onValueChange = {}, onSearch = {}, onClear = {})
        }
    }
}
