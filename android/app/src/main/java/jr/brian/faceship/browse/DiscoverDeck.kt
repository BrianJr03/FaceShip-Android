package jr.brian.faceship.browse

import android.text.format.Formatter
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.deck.ControlDeck
import jr.brian.faceship.deck.DeckTab
import jr.brian.faceship.dual.TouchActionButton
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbCategory
import jr.brian.faceship.mods.GbFile
import jr.brian.faceship.mods.GbFileBlocker
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbModDetails
import jr.brian.faceship.mods.GbSort
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.components.glassFill
import jr.brian.faceship.ui.failureReasonText
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.focus.deckControl
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.focusEdgeRoom
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.focus.isBackKey
import jr.brian.faceship.ui.theme.FsDeckPreviews
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsRailPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.isActive

/**
 * The deck's Discover tab wired to the same [browse] and [details] as the top screen. Whether its
 * keyboard is open ([typing]) lives in the deck's state, so the deck can make room for it.
 */
@Composable
fun DiscoverDeckRoute(
    browse: BrowseViewModel,
    details: ModDetailsViewModel,
    onModsIntent: (ModsIntent) -> Unit,
    typing: Boolean,
    onTypingChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    rail: Boolean = false,
    setupNeeded: Boolean = false,
) {
    val browseState by browse.state.collectAsStateWithLifecycle()
    val detailsState by details.state.collectAsStateWithLifecycle()
    val shownIds = remember(browseState.shownMods) { browseState.shownMods.mapTo(HashSet()) { it.id } }
    LaunchedEffect(shownIds) { details.onIntent(ModDetailsIntent.Shown(shownIds)) }
    DiscoverDeck(
        browse = browseState,
        details = detailsState,
        onBrowseIntent = browse::onIntent,
        onDetailsIntent = details::onIntent,
        onReady = { answerReady(it, detailsState, details::onIntent, onModsIntent) },
        typing = typing,
        onTypingChange = onTypingChange,
        modifier = modifier,
        rail = rail,
        setupNeeded = setupNeeded,
    )
}

/**
 * The search box (while [typing], its keyboard takes the rest of the panel), the list's order and
 * categories at their full height, then Install for the mod in focus on the showcase, with its
 * progress and the Turn on offer, in the space left (it scrolls when that is short), so it never
 * goes under the deck's Import and Play row. Touch only on the bottom screen. In the single
 * screen's [rail] (no Import and Play row) the gamepad reaches it too, B closes the keyboard, and
 * the whole panel scrolls instead, with the card's name and file in full, so all of it can be read.
 */
@Composable
fun DiscoverDeck(
    browse: BrowseUiState,
    details: ModDetailsUiState,
    onBrowseIntent: (BrowseIntent) -> Unit,
    onDetailsIntent: (ModDetailsIntent) -> Unit,
    onReady: (ReadyAnswer) -> Unit,
    modifier: Modifier = Modifier,
    typing: Boolean = false,
    onTypingChange: (Boolean) -> Unit = {},
    rail: Boolean = false,
    setupNeeded: Boolean = false,
) {
    val searchBox = remember { FocusRequester() }
    val panelScroll = rememberScrollState()
    val cardScroll = rememberScrollState()
    val gamepad = LocalDeckGamepad.current
    // In the rail, focus goes back to the box when the keyboard closes under it.
    val closeKeyboard = {
        onTypingChange(false)
        if (gamepad) runCatching { searchBox.requestFocus() }
    }
    Column(
        modifier = modifier
            .onKeyEvent { event ->
                if (!typing || !event.isBackKey()) return@onKeyEvent false
                if (event.type == KeyEventType.KeyDown) closeKeyboard()
                true
            }
            .then(if (rail && !typing) Modifier.railScroll(panelScroll) else Modifier),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        DeckSearchBox(
            query = browse.query,
            typing = typing,
            onClick = { onTypingChange(!typing) },
            modifier = Modifier.focusRequester(searchBox),
        )
        if (typing) {
            DeckKeyboard(
                modifier = Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                onType = { onBrowseIntent(BrowseIntent.QueryChanged(browse.query + it)) },
                onDelete = { onBrowseIntent(BrowseIntent.QueryChanged(browse.query.dropLast(1))) },
                onClear = { onBrowseIntent(BrowseIntent.ClearSearch) },
                onSearch = {
                    onBrowseIntent(BrowseIntent.Search)
                    closeKeyboard()
                },
            )
        } else {
            DeckFilters(browse = browse, onIntent = onBrowseIntent)
            DeckInstallCard(
                state = details,
                onIntent = onDetailsIntent,
                onReady = onReady,
                rail = rail,
                setupNeeded = setupNeeded,
                modifier = if (rail) Modifier else Modifier.weight(1f, fill = false).verticalScroll(cardScroll),
            )
        }
    }
}

/** Room above and below for the first and last controls' focus rings, which the scroll clips. */
@Composable
private fun Modifier.railScroll(state: ScrollState): Modifier =
    verticalScroll(state).padding(vertical = focusEdgeRoom())

@Composable
private fun DeckFilters(browse: BrowseUiState, onIntent: (BrowseIntent) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        SortChips(state = browse, onIntent = onIntent)
        CategoryChips(
            categories = if (browse.showCategories) browse.categories else emptyList(),
            selectedId = browse.categoryId,
            onPick = { onIntent(BrowseIntent.PickCategory(it)) },
            leading = { RiivolutionOnlyChip(state = browse, onIntent = onIntent) },
        )
    }
}

@Composable
private fun DeckSearchBox(query: String, typing: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Box(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.focus.minTarget)
            .deckControl(
                onClick = onClick,
                shape = FsTheme.shapes.pill,
                role = Role.Button,
                onClickLabel = stringResource(
                    if (typing) R.string.discover_keyboard_close else R.string.discover_keyboard_open,
                ),
            )
            .fsFill(glassFill(focused = typing), FsTheme.shapes.pill)
            .padding(horizontal = FsTheme.spacing.lg, vertical = FsTheme.spacing.sm),
        contentAlignment = Alignment.CenterStart,
    ) {
        Text(
            text = query.ifEmpty { stringResource(R.string.browse_search_hint) },
            style = FsTheme.typography.body,
            color = if (query.isEmpty()) colors.textTertiary else colors.textPrimary,
        )
    }
}

@Composable
private fun SortChips(state: BrowseUiState, onIntent: (BrowseIntent) -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier.fillMaxWidth().selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        SortChipItems(state = state, onIntent = onIntent, modifier = Modifier.weight(1f))
    }
}

/**
 * The offer after an install, else the running install, else Install for the mod in focus up top.
 * In the [rail] the offer shows only in the showcase beside it, so the card shows the mod as
 * installed and leaves focus there ([DeckCardFocus.Offer]). There, a card with no button takes
 * gamepad focus itself, so D-pad scrolls its text into view, and focus inside the card follows the
 * install ([ModDetailsUiState.deckCardFocus]). As the install moves on, the card scrolls fully into
 * view, buttons included ([deckCardInView]).
 */
@Composable
private fun DeckInstallCard(
    state: ModDetailsUiState,
    onIntent: (ModDetailsIntent) -> Unit,
    onReady: (ReadyAnswer) -> Unit,
    modifier: Modifier = Modifier,
    rail: Boolean = false,
    setupNeeded: Boolean = false,
) {
    val focus = state.deckCardFocus
    val requesters = remember { DeckCardFocus.entries.associateWith { FocusRequester() } }
    val hold = remember { DeckCardFocusHold() }
    // Read while composing, before the old button leaves and takes focus with it.
    val follow = remember(focus) { rail && hold.follow(focus) }
    LaunchedEffect(focus) {
        if (!follow) return@LaunchedEffect
        withFrameNanos { }
        // The lost focus can land in the showcase after the first ask, so ask until it holds.
        try {
            repeat(CARD_FOCUS_FRAMES) {
                runCatching { requesters.getValue(focus).requestFocus() }
                withFrameNanos { }
                if (hold.inCard) return@LaunchedEffect
            }
        } finally {
            if (isActive) hold.settle()
        }
    }
    val cardFocus = if (rail && focus == DeckCardFocus.Card) {
        Modifier.focusRequester(requesters.getValue(DeckCardFocus.Card)).readOnlyFocus()
    } else {
        Modifier
    }
    FsCard(
        modifier = modifier
            .deckCardInView(state.deckCardPhase(rail))
            .onFocusChanged { hold.onFocusChanged(it.hasFocus) }
            .then(cardFocus),
    ) {
        when {
            state.deckShowsOffer(rail) -> DeckReady(
                modName = state.installTarget?.modName.orEmpty(),
                on = state.readyOn,
                setupNeeded = setupNeeded,
                onReady = onReady,
            )
            state.installing -> DeckInstalling(
                state = state,
                onIntent = onIntent,
                cancelFocus = requesters.getValue(DeckCardFocus.Cancel),
            )
            else -> DeckCardContent(
                card = state.deckCard,
                install = state.install,
                onIntent = onIntent,
                rail = rail,
                installFocus = requesters.getValue(DeckCardFocus.Install),
            )
        }
    }
}

private const val CARD_FOCUS_FRAMES = 10

/** A gamepad stop on text with nothing to press: shows the focus ring, A does nothing. */
private fun Modifier.readOnlyFocus(): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    fsFocusIndication(source, FsTheme.shapes.large, FsTheme.focus.scaleRow)
        .focusControl(onActivate = {}, interactionSource = source)
}

@Composable
private fun DeckReady(modName: String, on: Boolean, setupNeeded: Boolean, onReady: (ReadyAnswer) -> Unit) {
    val answers = readyAnswers(on, setupNeeded)
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(stringResource(R.string.discover_ready_title))
        CardText(stringResource(readyMessageRes(on), modName))
        TouchActionButton(
            text = stringResource(answers.first().labelRes),
            onClick = { onReady(answers.first()) },
            primary = true,
            compact = true,
            modifier = Modifier.fillMaxWidth(),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
            answers.drop(1).forEach { answer ->
                TouchActionButton(
                    text = stringResource(answer.labelRes),
                    onClick = { onReady(answer) },
                    compact = true,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
private fun DeckInstalling(state: ModDetailsUiState, onIntent: (ModDetailsIntent) -> Unit, cancelFocus: FocusRequester) {
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(stringResource(R.string.discover_deck_installing, state.installTarget?.modName.orEmpty()))
        InstallProgress(state.install)
        if (state.install is InstallStatus.Downloading) {
            TouchActionButton(
                text = stringResource(R.string.details_cancel),
                onClick = { onIntent(ModDetailsIntent.CancelInstall) },
                compact = true,
                modifier = Modifier.fillMaxWidth().focusRequester(cancelFocus),
            )
        }
    }
}

@Composable
private fun DeckCardContent(
    card: DeckCard,
    install: InstallStatus,
    onIntent: (ModDetailsIntent) -> Unit,
    rail: Boolean,
    installFocus: FocusRequester,
) {
    when (card) {
        DeckCard.None -> CardText(stringResource(R.string.discover_deck_pick))
        is DeckCard.Loading -> CardWithText(card.mod.name, stringResource(R.string.discover_deck_checking))
        is DeckCard.Problem -> CardWithText(
            title = card.mod.name,
            text = when (val problem = card.problem) {
                BrowseProblem.Offline -> stringResource(R.string.discover_deck_offline)
                is BrowseProblem.Error -> stringResource(R.string.discover_deck_problem, failureReasonText(problem.reason))
            },
        )
        is DeckCard.Blocked -> CardWithText(
            title = card.details.name,
            text = card.file?.let { blockerText(it) } ?: stringResource(R.string.details_no_files),
            warning = true,
        )
        is DeckCard.NotRiivolution -> NotRiivolutionNotice(card.details.name)
        is DeckCard.Ready -> if (rail) {
            RailReadyToInstall(card = card, install = install, onIntent = onIntent, installFocus = installFocus)
        } else {
            DeckReadyToInstall(card = card, install = install, onIntent = onIntent)
        }
    }
}

/** Name and file beside Install, one line each, so Install shows beside the filters on the deck. */
@Composable
private fun DeckReadyToInstall(card: DeckCard.Ready, install: InstallStatus, onIntent: (ModDetailsIntent) -> Unit) {
    val last = install.takeIf { it.fileId == card.file.id } ?: InstallStatus.Idle
    val installed = last is InstallStatus.Installed
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
                CardTitle(card.details.name, maxLines = 1)
                CardText(
                    stringResource(
                        R.string.discover_file_size,
                        card.file.name,
                        Formatter.formatShortFileSize(LocalContext.current, card.file.sizeBytes),
                    ),
                    maxLines = 1,
                )
            }
            TouchActionButton(
                text = stringResource(installLabel(installed, card.update)),
                onClick = { onIntent(ModDetailsIntent.InstallDeckCard) },
                enabled = !installed,
                primary = true,
                compact = true,
            )
        }
        InstallProgress(last)
    }
}

/**
 * The rail's narrow card: name and file in full, any progress or error, then Install last, so
 * focusing Install scrolls the whole card into view above it.
 */
@Composable
private fun RailReadyToInstall(
    card: DeckCard.Ready,
    install: InstallStatus,
    onIntent: (ModDetailsIntent) -> Unit,
    installFocus: FocusRequester,
) {
    val last = install.takeIf { it.fileId == card.file.id } ?: InstallStatus.Idle
    val installed = last is InstallStatus.Installed
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(card.details.name)
        CardText(
            stringResource(
                R.string.discover_file_size,
                card.file.name,
                Formatter.formatShortFileSize(LocalContext.current, card.file.sizeBytes),
            ),
        )
        InstallProgress(last)
        TouchActionButton(
            text = stringResource(installLabel(installed, card.update)),
            onClick = { onIntent(ModDetailsIntent.InstallDeckCard) },
            enabled = !installed,
            primary = true,
            compact = true,
            modifier = Modifier.fillMaxWidth().focusRequester(installFocus),
        )
    }
}

@Composable
private fun CardWithText(title: String, text: String, warning: Boolean = false) {
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(title)
        CardText(text = text, warning = warning)
    }
}

@Composable
private fun CardTitle(text: String, maxLines: Int = Int.MAX_VALUE) {
    Text(
        text = text,
        style = FsTheme.typography.title,
        color = FsTheme.colors.textPrimary,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun CardText(text: String, warning: Boolean = false, maxLines: Int = Int.MAX_VALUE) {
    Text(
        text = text,
        style = FsTheme.typography.body,
        color = if (warning) FsTheme.colors.warning else FsTheme.colors.textSecondary,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

private fun previewDetails(mod: GbMod, file: GbFile) = GbModDetails(
    id = mod.id,
    name = mod.name,
    author = mod.author,
    category = mod.category,
    version = "",
    summary = "",
    description = "",
    downloads = 0,
    likes = 0,
    views = 0,
    updatedEpochSeconds = 0,
    screenshots = emptyList(),
    files = listOf(file),
    elsewhere = emptyList(),
    pageUrl = "",
)

@FsPreviews
@Composable
private fun DiscoverDeckInstallPreview() {
    FsTheme {
        val mod = previewMod(
            id = 1,
            name = stringResource(R.string.preview_mod_name),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        DiscoverDeck(
            browse = BrowseUiState(status = BrowseStatus.Ready),
            details = ModDetailsUiState(
                focused = mod,
                focusedDetails = previewDetails(mod, file),
                install = InstallStatus.Downloading(file.id, 1_500_000, file.sizeBytes),
                installTarget = InstallTarget(mod.id, mod.name, file.name),
            ),
            onBrowseIntent = {},
            onDetailsIntent = {},
            onReady = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DiscoverDeckBlockedPreview() {
    FsTheme {
        val mod = previewMod(
            id = 2,
            name = stringResource(R.string.preview_mod_name_2),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(2, stringResource(R.string.preview_gb_file_archived), GbArchiveFormat.ZIP, GbFileBlocker.ARCHIVED)
        DiscoverDeck(
            browse = BrowseUiState(
                sort = GbSort.Newest,
                status = BrowseStatus.Ready,
                categories = listOf(
                    GbCategory(1, stringResource(R.string.preview_gb_category_files), 25),
                    GbCategory(2, stringResource(R.string.preview_gb_category_maps), 18),
                    GbCategory(3, stringResource(R.string.preview_gb_category_skins), 6),
                ),
                categoryId = 2,
            ),
            details = ModDetailsUiState(focused = mod, focusedDetails = previewDetails(mod, file)),
            onBrowseIntent = {},
            onDetailsIntent = {},
            onReady = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DiscoverDeckReadyPreview() {
    FsTheme {
        val name = stringResource(R.string.preview_mod_name)
        DiscoverDeck(
            browse = BrowseUiState(status = BrowseStatus.Ready),
            details = ModDetailsUiState(
                install = InstallStatus.Installed(1, listOf(name)),
                installTarget = InstallTarget(1, name, name),
                readyToPlay = true,
            ),
            onBrowseIntent = {},
            onDetailsIntent = {},
            onReady = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

/** The Thor's deck: search, both sort chips, the categories and Install all show at once. */
@FsDeckPreviews
@Composable
private fun DiscoverDeckOnThorPreview() {
    FsTheme {
        val mod = previewMod(
            id = 1,
            name = stringResource(R.string.preview_mod_name),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        ControlDeck(
            tab = DeckTab.Discover,
            mods = ModsUiState(loading = false),
            onSelectTab = {},
            onModsIntent = {},
            discover = { modifier ->
                DiscoverDeck(
                    browse = BrowseUiState(
                        status = BrowseStatus.Ready,
                        categories = listOf(
                            GbCategory(1, stringResource(R.string.preview_gb_category_files), 25),
                            GbCategory(2, stringResource(R.string.preview_gb_category_maps), 18),
                            GbCategory(3, stringResource(R.string.preview_gb_category_skins), 6),
                        ),
                    ),
                    details = ModDetailsUiState(focused = mod, focusedDetails = previewDetails(mod, file)),
                    onBrowseIntent = {},
                    onDetailsIntent = {},
                    onReady = {},
                    modifier = modifier,
                )
            },
        )
    }
}

/** Typing on the Thor's deck: Import and Play step aside so the field and every key fit. */
@FsDeckPreviews
@Composable
private fun DiscoverDeckTypingOnThorPreview() {
    FsTheme {
        ControlDeck(
            tab = DeckTab.Discover,
            mods = ModsUiState(loading = false),
            onSelectTab = {},
            onModsIntent = {},
            typing = true,
            discover = { modifier ->
                DiscoverDeck(
                    browse = BrowseUiState(status = BrowseStatus.Ready, query = stringResource(R.string.preview_gb_query)),
                    details = ModDetailsUiState(),
                    onBrowseIntent = {},
                    onDetailsIntent = {},
                    onReady = {},
                    typing = true,
                    modifier = modifier,
                )
            },
        )
    }
}

@Composable
private fun RailDiscoverPreview(details: ModDetailsUiState) {
    ControlDeck(
        tab = DeckTab.Discover,
        mods = ModsUiState(loading = false),
        onSelectTab = {},
        onModsIntent = {},
        rail = true,
        discover = { modifier ->
            DiscoverDeck(
                browse = BrowseUiState(
                    status = BrowseStatus.Ready,
                    categories = listOf(
                        GbCategory(1, stringResource(R.string.preview_gb_category_files), 25),
                        GbCategory(2, stringResource(R.string.preview_gb_category_maps), 18),
                        GbCategory(3, stringResource(R.string.preview_gb_category_skins), 6),
                    ),
                ),
                details = details,
                onBrowseIntent = {},
                onDetailsIntent = {},
                onReady = {},
                rail = true,
                modifier = modifier,
            )
        },
    )
}

/** The rail: no Import and Play row; the panel scrolls to the card's full name, file and error. */
@FsRailPreviews
@Composable
private fun DiscoverDeckOnRailPreview() {
    FsTheme {
        val mod = previewMod(
            id = 1,
            name = stringResource(R.string.preview_mod_name),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        RailDiscoverPreview(
            details = ModDetailsUiState(
                focused = mod,
                focusedDetails = previewDetails(mod, file),
                install = InstallStatus.Failed(file.id, BrowseProblem.Error(stringResource(R.string.preview_gb_install_error))),
            ),
        )
    }
}

/** The rail with a card that has no button: the card itself takes gamepad focus. */
@FsRailPreviews
@Composable
private fun DiscoverDeckOnRailBlockedPreview() {
    FsTheme {
        val mod = previewMod(
            id = 2,
            name = stringResource(R.string.preview_mod_name_2),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(2, stringResource(R.string.preview_gb_file_archived), GbArchiveFormat.ZIP, GbFileBlocker.ARCHIVED)
        RailDiscoverPreview(details = ModDetailsUiState(focused = mod, focusedDetails = previewDetails(mod, file)))
    }
}
