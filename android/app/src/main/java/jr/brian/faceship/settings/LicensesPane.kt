package jr.brian.faceship.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.home.ScrollingReportText
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Open source licenses, in place of the settings list: every component the app ships (from
 * make-notices.sh's assets), and one's full license text when picked. Back or B goes up a level;
 * [onClose] leaves for the settings.
 */
@Composable
internal fun LicensesPane(onClose: () -> Unit, modifier: Modifier = Modifier, contentPadding: PaddingValues = PaddingValues()) {
    val assets = LocalContext.current.assets
    val notices by produceState<Result<List<NoticeEntry>>?>(null) { value = loadNotices(assets) }
    var openIndex by rememberSaveable { mutableStateOf<Int?>(null) }
    var returnTo by rememberSaveable { mutableStateOf<Int?>(null) }
    val listState = rememberLazyListState()
    val open = openIndex?.let { notices?.getOrNull()?.getOrNull(it) }
    if (open != null) {
        val close = {
            returnTo = openIndex
            openIndex = null
        }
        BackHandler(onBack = close)
        val text by produceState<Result<String>?>(null, open) { value = loadNoticeText(assets, open) }
        NoticeText(entry = open, text = text, onBack = close, modifier = modifier, contentPadding = contentPadding)
    } else {
        BackHandler(onBack = onClose)
        LicensesList(
            notices = notices,
            onOpen = { openIndex = it },
            onBack = onClose,
            listState = listState,
            focusIndex = returnTo,
            modifier = modifier,
            contentPadding = contentPadding,
        )
    }
}

/**
 * The app's own notice with its source links, then each component under its kind. Focus starts
 * on Back, or on [focusIndex]'s row when coming back from its text.
 */
@Composable
internal fun LicensesList(
    notices: Result<List<NoticeEntry>>?,
    onOpen: (Int) -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    listState: LazyListState = rememberLazyListState(),
    focusIndex: Int? = null,
    contentPadding: PaddingValues = PaddingValues(),
) {
    val back = remember { FocusRequester() }
    val returned = remember { FocusRequester() }
    val entries = notices?.getOrNull().orEmpty()
    LaunchedEffect(Unit) {
        val onRow = focusIndex != null && runCatching { returned.requestFocus() }.isSuccess
        if (!onRow) runCatching { back.requestFocus() }
    }
    LazyColumn(
        modifier = modifier,
        state = listState,
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        item(key = "back") {
            FsButton(
                text = stringResource(R.string.licenses_back),
                onClick = onBack,
                style = FsButtonStyle.Secondary,
                modifier = Modifier.focusRequester(back),
            )
        }
        item(key = "app") { AppNotice() }
        when {
            notices == null -> item(key = "status") { NoticeStatus(stringResource(R.string.licenses_loading)) }
            entries.isEmpty() -> item(key = "status") { NoticeStatus(stringResource(R.string.licenses_failed)) }
        }
        NoticeKind.entries.forEach { kind ->
            val ofKind = entries.withIndex().filter { it.value.kind == kind }
            if (ofKind.isEmpty()) return@forEach
            item(key = "kind-${kind.key}") { KindTitle(stringResource(kind.titleRes)) }
            items(ofKind, key = { it.index }) { (index, entry) ->
                NoticeRow(
                    entry = entry,
                    onClick = { onOpen(index) },
                    modifier = if (index == focusIndex) Modifier.focusRequester(returned) else Modifier,
                )
            }
        }
    }
}

@Composable
private fun AppNotice(modifier: Modifier = Modifier) {
    val uriHandler = LocalUriHandler.current
    val source = stringResource(R.string.licenses_source_url)
    val upstream = stringResource(R.string.licenses_upstream_url)
    FsCard(modifier = modifier) {
        Text(
            text = stringResource(R.string.licenses_app_notice),
            style = FsTheme.typography.body,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.padding(FsTheme.spacing.sm),
        )
        FsFocusRow(onClick = { runCatching { uriHandler.openUri(source) } }) {
            FsRowText(title = stringResource(R.string.licenses_source), description = source)
        }
        FsFocusRow(onClick = { runCatching { uriHandler.openUri(upstream) } }) {
            FsRowText(title = stringResource(R.string.licenses_upstream), description = upstream)
        }
    }
}

@Composable
private fun KindTitle(title: String, modifier: Modifier = Modifier) {
    Text(
        text = title,
        style = FsTheme.typography.title,
        color = FsTheme.colors.textPrimary,
        modifier = modifier
            .padding(start = FsTheme.spacing.xs, top = FsTheme.spacing.md)
            .semantics { heading() },
    )
}

@Composable
private fun NoticeStatus(message: String, modifier: Modifier = Modifier) {
    Text(text = message, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary, modifier = modifier)
}

@Composable
private fun NoticeRow(entry: NoticeEntry, onClick: () -> Unit, modifier: Modifier = Modifier) {
    FsFocusRow(onClick = onClick, modifier = modifier) {
        FsRowText(title = entry.name, description = noticeDescription(entry))
    }
}

@Composable
private fun noticeDescription(entry: NoticeEntry): String = if (entry.version.isEmpty()) {
    entry.license
} else {
    stringResource(R.string.licenses_entry_description, entry.version, entry.license)
}

/** One component's license text, which scrolls with the D-pad, under Back and its name. */
@Composable
internal fun NoticeText(
    entry: NoticeEntry,
    text: Result<String>?,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(),
) {
    Column(
        modifier = modifier
            .fillMaxSize()
            .padding(contentPadding),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
    ) {
        FsButton(text = stringResource(R.string.licenses_back), onClick = onBack, style = FsButtonStyle.Secondary)
        FsRowText(title = entry.name, description = noticeDescription(entry))
        when {
            text == null -> NoticeStatus(stringResource(R.string.licenses_loading))
            text.isFailure -> NoticeStatus(stringResource(R.string.licenses_text_failed))
            else -> ScrollingReportText(text = text.getOrThrow(), modifier = Modifier.weight(1f))
        }
    }
}

private val PREVIEW_ENTRIES = listOf(
    NoticeEntry(NoticeKind.App, "FaceShip Android", "", "GPL-3.0-or-later", "faceship-GPL-3.0.txt"),
    NoticeEntry(NoticeKind.Native, "SDL", "3.4.22", "Zlib", "sdl-LICENSE.txt"),
    NoticeEntry(NoticeKind.Rust, "zip", "9.9.0", "MIT", "rust-zip.txt"),
    NoticeEntry(NoticeKind.Android, "androidx.core:core", "1.17.0", "Apache-2.0", "apache-2.0.txt"),
)

private const val PREVIEW_TEXT = "Permission is granted to anyone to use this software for any purpose."

@FsPreviews
@Composable
private fun LicensesListPreview() {
    FsTheme {
        LicensesList(
            notices = Result.success(PREVIEW_ENTRIES),
            onOpen = {},
            onBack = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun NoticeTextPreview() {
    FsTheme {
        NoticeText(
            entry = PREVIEW_ENTRIES[1],
            text = Result.success(PREVIEW_TEXT),
            onBack = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}
