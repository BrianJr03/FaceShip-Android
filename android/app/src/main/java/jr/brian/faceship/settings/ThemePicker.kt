package jr.brian.faceship.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.theme.FsColors
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import jr.brian.faceship.ui.theme.fsColorsFor

/**
 * One row per theme, each with a swatch of its ground, panel and accent; "In use" marks [current].
 * A press applies the theme at once on both screens. A theme [canChoose] turns down stays listed,
 * dimmed, and says what it needs instead of its description.
 */
@Composable
internal fun ColumnScope.ThemeRows(
    current: ThemeChoice,
    canChoose: (ThemeChoice) -> Boolean,
    onIntent: (SettingsIntent) -> Unit,
) {
    val systemDark = isSystemInDarkTheme()
    Text(
        text = stringResource(R.string.settings_theme_title),
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = Modifier.padding(start = FsTheme.spacing.md, top = FsTheme.spacing.xs),
    )
    ThemeChoice.entries.forEach { theme ->
        ThemeRow(
            theme = theme,
            palette = fsColorsFor(theme, systemDark),
            inUse = theme == current,
            enabled = theme == current || canChoose(theme),
            onClick = { onIntent(SettingsIntent.SetTheme(theme)) },
        )
    }
    Spacer(Modifier.height(FsTheme.spacing.sm))
}

@Composable
private fun ThemeRow(theme: ThemeChoice, palette: FsColors, inUse: Boolean, enabled: Boolean, onClick: () -> Unit) {
    FsFocusRow(
        onClick = onClick,
        selected = inUse,
        role = Role.RadioButton,
        enabled = enabled,
        modifier = Modifier.semantics { selected = inUse },
    ) {
        ThemeSwatch(
            palette = palette,
            starGlyph = theme == ThemeChoice.Galaxy,
            modifier = if (enabled) Modifier else Modifier.alpha(FsTheme.sky.swatchDisabledAlpha),
        )
        Spacer(Modifier.width(FsTheme.spacing.md))
        FsRowText(
            title = stringResource(theme.labelRes),
            description = stringResource(if (enabled) theme.descriptionRes else R.string.settings_theme_needs_game_files),
            modifier = Modifier.weight(1f),
        )
        if (inUse) {
            Spacer(Modifier.width(FsTheme.spacing.lg))
            Text(
                text = stringResource(R.string.settings_in_use),
                style = FsTheme.typography.label,
                color = FsTheme.colors.accent,
            )
        }
    }
}

/**
 * A tiny screen in [palette]: its ground, a panel along the bottom and an accent dot, or a small
 * star in the accent when [starGlyph]. Decorative.
 */
@Composable
private fun ThemeSwatch(palette: FsColors, starGlyph: Boolean, modifier: Modifier = Modifier) {
    val sky = FsTheme.sky
    val shape = FsTheme.shapes.small
    Box(
        modifier = modifier
            .size(width = sky.swatchWidth, height = sky.swatchHeight)
            .clip(shape)
            .background(palette.background)
            .border(FsTheme.focus.borderWidth, FsTheme.colors.glassBorder, shape)
            .padding(FsTheme.spacing.xs),
    ) {
        if (starGlyph) {
            Icon(
                painter = painterResource(R.drawable.ic_swatch_star),
                contentDescription = null,
                tint = palette.accentFill,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .size(sky.swatchDot),
            )
        } else {
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .size(sky.swatchDot)
                    .clip(CircleShape)
                    .background(palette.accentFill),
            )
        }
        Box(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .fillMaxWidth()
                .height(sky.swatchDot)
                .clip(FsTheme.shapes.pill)
                .background(palette.surfaceHigh)
                .border(FsTheme.focus.borderWidth, palette.glassBorder, FsTheme.shapes.pill),
        )
    }
}

@FsPreviews
@Composable
private fun ThemeRowsPreview() {
    FsTheme {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            ThemeRows(current = ThemeChoice.Observatory, canChoose = { !it.needsGameFiles }, onIntent = {})
        }
    }
}

@FsPreviews
@Composable
private fun ThemeRowsOledPreview() {
    FsTheme(theme = ThemeChoice.Oled) {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            ThemeRows(current = ThemeChoice.Oled, canChoose = { true }, onIntent = {})
        }
    }
}

@FsPreviews
@Composable
private fun ThemeRowsGalaxyPreview() {
    FsTheme(theme = ThemeChoice.Galaxy) {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            ThemeRows(current = ThemeChoice.Galaxy, canChoose = { true }, onIntent = {})
        }
    }
}
