package jr.brian.faceship.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.components.glassFill
import jr.brian.faceship.ui.components.goldFill
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val WIDE_KEY = 1.5f
private const val SEARCH_KEY = 2f
private const val SPACE_KEY = 3f

/**
 * The deck's own touch keyboard: the bottom screen never takes input focus (the gamepad stays on
 * top), so the system keyboard can't open there. Letters, digits, space, delete, clear and Search.
 */
@Composable
fun DeckKeyboard(
    onType: (Char) -> Unit,
    onDelete: () -> Unit,
    onClear: () -> Unit,
    onSearch: () -> Unit,
    modifier: Modifier = Modifier,
    actionLabel: String = stringResource(R.string.browse_search),
) {
    val rows = listOf(
        stringResource(R.string.discover_keys_digits),
        stringResource(R.string.discover_keys_top),
        stringResource(R.string.discover_keys_middle),
        stringResource(R.string.discover_keys_bottom),
    )
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        rows.forEach { row ->
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
                row.forEach { letter ->
                    DeckKey(text = letter.toString(), onClick = { onType(letter) }, modifier = Modifier.weight(1f))
                }
            }
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
            DeckKey(stringResource(R.string.discover_key_clear), onClear, Modifier.weight(WIDE_KEY))
            DeckKey(stringResource(R.string.discover_key_space), { onType(' ') }, Modifier.weight(SPACE_KEY))
            DeckKey(stringResource(R.string.discover_key_delete), onDelete, Modifier.weight(WIDE_KEY))
            DeckKey(actionLabel, onSearch, Modifier.weight(SEARCH_KEY), primary = true)
        }
    }
}

@Composable
private fun DeckKey(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, primary: Boolean = false) {
    Box(
        modifier = modifier
            .heightIn(min = FsTheme.focus.minTarget)
            .fsFill(if (primary) goldFill() else glassFill(focused = false), FsTheme.shapes.small)
            .focusProperties { canFocus = false }
            .clickable(role = Role.Button, indication = ripple(), interactionSource = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = FsTheme.typography.body,
            color = if (primary) FsTheme.colors.onAccent else FsTheme.colors.textPrimary,
            textAlign = TextAlign.Center,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(horizontal = FsTheme.spacing.xs),
        )
    }
}

@FsPreviews
@Composable
private fun DeckKeyboardPreview() {
    FsTheme {
        DeckKeyboard(
            onType = {},
            onDelete = {},
            onClear = {},
            onSearch = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}
