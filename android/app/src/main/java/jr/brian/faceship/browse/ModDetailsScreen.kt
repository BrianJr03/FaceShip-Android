package jr.brian.faceship.browse

import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbFileBlocker
import jr.brian.faceship.mods.GbModDetails
import jr.brian.faceship.mods.GbScreenshot
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.launch

/** Screenshot height in [jr.brian.faceship.ui.theme.FsSpacing.xxxl] steps. */
private const val SHOT_HEIGHT_STEPS = 3

private const val KEY_HEADER = "header"
private const val KEY_STATUS = "status"
private const val KEY_INSTALLED = "installed"
private const val KEY_FILES = "files"
private const val KEY_NO_FILES = "no-files"
private const val KEY_SHOTS_TITLE = "shots-title"
private const val KEY_SHOTS = "shots"
private const val KEY_ABOUT_TITLE = "about-title"
private const val KEY_ABOUT = "about"
private const val KEY_FILE_PREFIX = "file:"

/**
 * A mod's page: files first (focus lands on the first one that installs), then screenshots and
 * the description. After an install, a banner says it is in Home turned off, with [onBackHome].
 */
@Composable
fun ModDetailsScreen(
    state: ModDetailsUiState,
    onIntent: (ModDetailsIntent) -> Unit,
    onBackHome: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val listState = rememberLazyListState()
    val firstInstall = remember { FocusRequester() }
    val details = state.details
    val firstInstallable = details?.files?.firstOrNull { it.installable }?.id
    LaunchedEffect(details?.id) {
        if (firstInstallable == null) return@LaunchedEffect
        // The list composes its rows at layout, after this effect starts.
        withFrameNanos { }
        runCatching { firstInstall.requestFocus() }
    }
    Surface(modifier = modifier.fillMaxSize(), color = FsTheme.colors.background) {
        LazyColumn(
            state = listState,
            contentPadding = screenPadding(),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
            modifier = Modifier
                .fillMaxSize()
                .scrollWhereFocusStops(listState),
        ) {
            item(key = KEY_HEADER) { DetailsHeader(state) }
            when {
                details != null -> {
                    installedBanner(state.install, details.name, onBackHome)
                    files(state, details, onIntent, firstInstallable, firstInstall)
                    screenshots(details.screenshots)
                    about(details.description)
                }
                state.problem != null -> item(key = KEY_STATUS) {
                    ProblemState(problem = state.problem, onRetry = { onIntent(ModDetailsIntent.Retry) })
                }
                else -> item(key = KEY_STATUS) { LoadingRow(stringResource(R.string.details_loading)) }
            }
        }
    }
}

/**
 * D-pad up/down move focus as usual; where there is nothing more to focus that way, the list
 * scrolls half a screen instead, so a long description can still be read.
 */
@Composable
private fun Modifier.scrollWhereFocusStops(state: LazyListState): Modifier {
    val focusManager = LocalFocusManager.current
    val scope = rememberCoroutineScope()
    val reduced = FsTheme.motion.reduced
    return onKeyEvent { event ->
        val direction = when (event.key) {
            Key.DirectionDown -> FocusDirection.Down
            Key.DirectionUp -> FocusDirection.Up
            else -> return@onKeyEvent false
        }
        if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
        if (!focusManager.moveFocus(direction)) {
            val half = state.layoutInfo.viewportSize.height / 2f
            val by = if (direction == FocusDirection.Down) half else -half
            scope.launch { if (reduced) state.scrollBy(by) else state.animateScrollBy(by) }
        }
        true
    }
}

@Composable
private fun DetailsHeader(state: ModDetailsUiState, modifier: Modifier = Modifier) {
    val mod = state.mod ?: return
    val details = state.details
    Column(modifier = modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(
            text = details?.name ?: mod.name,
            style = FsTheme.typography.display,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            text = stringResource(R.string.details_meta, details?.author ?: mod.author, details?.category ?: mod.category),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
        )
        details?.summary?.takeIf { it.isNotBlank() }?.let { summary ->
            Text(text = summary, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
        }
    }
}

private fun LazyListScope.installedBanner(install: InstallStatus, name: String, onBackHome: () -> Unit) {
    if (install !is InstallStatus.Installed) return
    item(key = KEY_INSTALLED) {
        val backHome = remember { FocusRequester() }
        LaunchedEffect(Unit) { runCatching { backHome.requestFocus() } }
        StatusBanner(
            tone = StatusTone.Info,
            title = stringResource(R.string.details_installed_title),
            message = stringResource(R.string.details_installed_message, name),
            modifier = Modifier.padding(vertical = FsTheme.spacing.sm),
            action = {
                FsButton(
                    text = stringResource(R.string.details_back_home),
                    onClick = onBackHome,
                    modifier = Modifier.focusRequester(backHome).bringIntoViewOnFocus(),
                )
            },
        )
    }
}

private fun LazyListScope.files(
    state: ModDetailsUiState,
    details: GbModDetails,
    onIntent: (ModDetailsIntent) -> Unit,
    firstInstallable: Long?,
    firstInstall: FocusRequester,
) {
    item(key = KEY_FILES) { SectionTitle(stringResource(R.string.details_files)) }
    if (details.files.isEmpty()) {
        item(key = KEY_NO_FILES) {
            Text(
                text = stringResource(R.string.details_no_files),
                style = FsTheme.typography.body,
                color = FsTheme.colors.textSecondary,
            )
        }
    }
    items(details.files, key = { KEY_FILE_PREFIX + it.id }) { file ->
        GbFileRow(
            file = file,
            install = if (state.install.fileId == file.id) state.install else InstallStatus.Idle,
            busy = state.installing,
            onIntent = onIntent,
            buttonFocus = if (file.id == firstInstallable) firstInstall else null,
        )
    }
}

private fun LazyListScope.screenshots(shots: List<GbScreenshot>) {
    if (shots.isEmpty()) return
    item(key = KEY_SHOTS_TITLE) { SectionTitle(stringResource(R.string.details_screenshots)) }
    item(key = KEY_SHOTS) {
        LazyRow(
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            contentPadding = PaddingValues(FsTheme.focus.ringGap + FsTheme.focus.ringWidth),
        ) {
            itemsIndexed(shots, key = { index, shot -> "$index:${shot.smallUrl}" }) { index, shot ->
                Screenshot(shot = shot, index = index, count = shots.size)
            }
        }
    }
}

/** Focusable, so the D-pad can scroll through the row. */
@Composable
private fun Screenshot(shot: GbScreenshot, index: Int, count: Int, modifier: Modifier = Modifier) {
    val source = remember { MutableInteractionSource() }
    GbThumbnail(
        url = shot.smallUrl,
        contentDescription = shot.caption.ifBlank { stringResource(R.string.details_screenshot, index + 1, count) },
        modifier = modifier
            .height(FsTheme.spacing.xxxl * SHOT_HEIGHT_STEPS)
            .bringIntoViewOnFocus()
            .fsFocusIndication(source, FsTheme.shapes.small, FsTheme.focus.scaleRow)
            .focusable(interactionSource = source),
    )
}

private fun LazyListScope.about(description: String) {
    if (description.isBlank()) return
    item(key = KEY_ABOUT_TITLE) { SectionTitle(stringResource(R.string.details_description)) }
    item(key = KEY_ABOUT) {
        Text(text = description, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
    }
}

@Composable
private fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = FsTheme.typography.title,
        color = FsTheme.colors.textPrimary,
        modifier = modifier
            .padding(top = FsTheme.spacing.lg)
            .semantics { heading() },
    )
}

@FsPreviews
@Composable
private fun ModDetailsScreenPreview() {
    FsTheme {
        val mod = previewMod(
            id = 1,
            name = stringResource(R.string.preview_mod_name),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val zip = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        ModDetailsScreen(
            state = ModDetailsUiState(
                mod = mod,
                details = GbModDetails(
                    id = mod.id,
                    name = mod.name,
                    author = mod.author,
                    category = mod.category,
                    version = "",
                    summary = "",
                    description = stringResource(R.string.preview_gb_description),
                    downloads = 0,
                    likes = 0,
                    views = 0,
                    updatedEpochSeconds = 0,
                    screenshots = emptyList(),
                    files = listOf(
                        zip,
                        previewFile(
                            2,
                            stringResource(R.string.preview_gb_file_7z),
                            GbArchiveFormat.SEVEN_ZIP,
                            GbFileBlocker.NOT_ZIP,
                        ),
                    ),
                    elsewhere = emptyList(),
                    pageUrl = "",
                ),
                install = InstallStatus.Installed(zip.id, listOf(mod.name)),
            ),
            onIntent = {},
            onBackHome = {},
        )
    }
}

@FsPreviews
@Composable
private fun ModDetailsOfflinePreview() {
    FsTheme {
        ModDetailsScreen(
            state = ModDetailsUiState(
                mod = previewMod(
                    id = 1,
                    name = stringResource(R.string.preview_mod_name),
                    author = stringResource(R.string.preview_gb_author),
                    category = stringResource(R.string.preview_gb_category),
                ),
                problem = BrowseProblem.Offline,
            ),
            onIntent = {},
            onBackHome = {},
        )
    }
}
