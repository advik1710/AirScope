package io.github.advik1710.airscope

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay

private const val SHEET = 0.72f
private val PANEL = 360.dp

@Composable
fun AirScopeScreen(model: AppModel) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                model.tick()
                delay(1000)
            }
        }
    }
    val browser = LocalUriHandler.current
    val links = remember(browser) {
        object : UriHandler {
            override fun openUri(uri: String) {
                // Some devices have no browser, and opening a link there throws.
                runCatching { browser.openUri(uri) }.onFailure { model.say("No app on this device can open the link.") }
            }
        }
    }
    CompositionLocalProvider(LocalUriHandler provides links) {
        BoxWithConstraints(
            Modifier.fillMaxSize().background(Palette.Surface).windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout)),
        ) {
            val wide = maxWidth >= 600.dp
            BackHandler(model.selected != null) { model.clearSelection() }
            BackHandler(model.search != Search.Closed) { model.clearSearch() }
            Column {
                TopBar(model, wide)
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) { Stage(model, wide, maxHeight) }
                Footer(model, wide)
            }
            if (model.search != Search.Closed) {
                val place = if (wide) Modifier.align(Alignment.TopCenter).padding(top = 60.dp).width(420.dp) else Modifier.padding(start = 12.dp, end = 12.dp, top = 108.dp)
                Results(model, place)
            }
            model.info?.let { InfoDialog(model, it) }
        }
    }
}

@Composable
private fun TopBar(model: AppModel, wide: Boolean) {
    val brand: @Composable () -> Unit = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Plane, null, Modifier.size(22.dp), tint = Palette.Accent)
            Spacer(Modifier.width(8.dp))
            Text("AirScope", style = LocalFonts.current.sans(16, medium = true))
        }
    }
    val actions: @Composable () -> Unit = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            val color = when (model.connection) {
                Connection.LIVE -> Palette.Good
                Connection.FAILED -> Palette.Bad
                else -> Palette.Accent
            }
            Box(Modifier.size(7.dp).background(color, CircleShape))
            Spacer(Modifier.width(8.dp))
            Text(model.connection.label, style = LocalFonts.current.sans(13, Palette.Text2), maxLines = 1)
            Spacer(Modifier.width(4.dp))
            IconAction(Icons.About, "About AirScope") { model.info = Info.ABOUT }
            IconAction(Icons.Settings, "Settings") { model.openSettings() }
        }
    }
    if (wide) {
        Row(Modifier.fillMaxWidth().height(60.dp).padding(start = 16.dp, end = 4.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            brand()
            SearchField(model, Modifier.padding(horizontal = 16.dp).weight(1f, fill = false).widthIn(max = 420.dp))
            actions()
        }
    } else {
        Column(Modifier.padding(bottom = 8.dp)) {
            Row(Modifier.fillMaxWidth().height(52.dp).padding(start = 16.dp, end = 4.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                brand()
                actions()
            }
            SearchField(model, Modifier.padding(horizontal = 12.dp))
        }
    }
}

@Composable
private fun SearchField(model: AppModel, modifier: Modifier) {
    val fonts = LocalFonts.current
    val focus = LocalFocusManager.current
    var focused by remember { mutableStateOf(false) }
    val hint = "Callsign, registration or route"
    BasicTextField(
        value = model.query,
        onValueChange = model::type,
        singleLine = true,
        textStyle = fonts.sans(15),
        cursorBrush = SolidColor(Palette.Accent),
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Characters, autoCorrectEnabled = false, imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { model.searchNow(); focus.clearFocus() }),
        modifier = modifier.fillMaxWidth().onFocusChanged { focused = it.isFocused }.semantics { contentDescription = "Search callsign, registration, ICAO24 or route" },
    ) { field ->
        val shape = RoundedCornerShape(8.dp)
        Row(
            Modifier.heightIn(min = 48.dp).background(Palette.Deep, shape).border(1.dp, if (focused) Palette.Accent else Palette.Line, shape).padding(start = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Search, null, Modifier.size(18.dp), tint = Palette.Text3)
            Box(Modifier.weight(1f).padding(horizontal = 10.dp)) {
                if (model.query.isEmpty()) Text(hint, style = fonts.sans(15, Palette.Text3), maxLines = 1, overflow = TextOverflow.Ellipsis)
                field()
            }
            if (model.query.isNotEmpty()) IconAction(Icons.Close, "Clear search") { model.clearSearch() }
        }
    }
}

@Composable
private fun Results(model: AppModel, place: Modifier) {
    val fonts = LocalFonts.current
    val focus = LocalFocusManager.current
    val shape = RoundedCornerShape(12.dp)
    // Kept above the keyboard, so every result can be reached.
    Box(place.imePadding()) {
        Column(
            Modifier.fillMaxWidth().heightIn(max = 420.dp).clip(shape).background(Palette.Raised).border(1.dp, Palette.Line, shape)
                .clickable(interactionSource = null, indication = null) {}.verticalScroll(rememberScrollState()).padding(4.dp),
        ) {
            when (val search = model.search) {
                Search.Closed -> Unit
                Search.Running -> Text("Searching", Modifier.padding(12.dp), style = fonts.sans(14, Palette.Text2))
                is Search.Failed -> {
                    Text(search.message, Modifier.padding(12.dp), style = fonts.sans(14, Palette.Text2))
                    TextAction("Try again", Modifier.padding(horizontal = 4.dp)) { model.searchNow() }
                }
                is Search.Note -> Text(search.message, Modifier.padding(12.dp), style = fonts.sans(14, Palette.Text2))
                is Search.Route -> RouteResults(search, retry = model::searchNow) { focus.clearFocus(); model.choose(it) }
                is Search.Found -> {
                    if (search.items.isEmpty()) {
                        val text = buildAnnotatedString {
                            append("No aircraft found. Callsigns must match exactly. You can also try a six-character ICAO24 code, or put ")
                            withStyle(SpanStyle(Palette.Text, fontWeight = FontWeight.Medium)) { append("reg:") }
                            append(" before a registration. For a route, enter two airport codes, such as ")
                            withStyle(SpanStyle(Palette.Text, fontWeight = FontWeight.Medium)) { append("LHR-JFK") }
                            append(".")
                        }
                        Text(text, Modifier.padding(12.dp), style = fonts.sans(14, Palette.Text2))
                    }
                    for (item in search.items.take(8)) AircraftRow(item) { focus.clearFocus(); model.choose(item) }
                    if (search.items.size > 8) Text("Showing 8 of ${search.items.size} matches", Modifier.padding(12.dp), style = fonts.sans(12, Palette.Text3))
                }
            }
        }
    }
}

@Composable
private fun AircraftRow(item: Aircraft, onClick: () -> Unit) {
    val fonts = LocalFonts.current
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button, onClick = onClick).heightIn(min = 52.dp).padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(item.callsign.ifEmpty { "No callsign" }, style = fonts.mono(14, medium = true))
            Text(listOf(item.hex.uppercase(), item.type).filter { it.isNotEmpty() }.joinToString(" · "), style = fonts.sans(12, Palette.Text2))
        }
        Text(item.altitudeText, style = fonts.mono(13, Palette.Text2))
    }
}

@Composable
private fun RouteResults(route: Search.Route, retry: () -> Unit, onChoose: (Aircraft) -> Unit) {
    val fonts = LocalFonts.current
    Column(Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
        Text("${route.from.code} to ${route.to.code}", style = fonts.mono(16, medium = true))
        Text("${route.from.name} to ${route.to.name}", Modifier.padding(top = 2.dp), style = fonts.sans(12, Palette.Text2))
    }
    RoutePart("Live now", route.live, retry) { items ->
        if (items.isEmpty()) Note("No live aircraft found. Not every flight has a listed route or is in range of a receiver.")
        for (item in items) AircraftRow(item) { onChoose(item) }
    }
    RoutePart("Scheduled", route.scheduled, retry) { flights ->
        if (flights == null) {
            Note("Timetables are not set up on this Worker")
            return@RoutePart
        }
        if (flights.isEmpty()) Note("No departures found in the next day")
        for (flight in flights) {
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(horizontal = 12.dp, vertical = 6.dp).semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(end = 12.dp)) {
                    Text(flight.number, style = fonts.mono(14, medium = true))
                    Text(flight.airline, style = fonts.sans(12, Palette.Text2))
                }
                Text(listOf(flight.departs, flight.arrives).filter { it.isNotEmpty() }.joinToString(" – "), style = fonts.mono(12, Palette.Text2))
            }
        }
        val credit = buildAnnotatedString {
            if (flights.isNotEmpty()) append("Times are local to each airport. ")
            append("Timetable from ")
            link("AeroDataBox", "https://aerodatabox.com/")
        }
        Text(credit, Modifier.padding(12.dp), style = fonts.sans(13, Palette.Text2))
    }
}

@Composable
private fun <T> RoutePart(title: String, part: Part<T>, retry: () -> Unit, content: @Composable (T) -> Unit) {
    Text(title, Modifier.padding(start = 12.dp, end = 12.dp, top = 12.dp, bottom = 2.dp).semantics { heading() }, style = LocalFonts.current.sans(13, medium = true))
    when (part) {
        Part.Waiting -> Note("Searching")
        is Part.Failed -> {
            Note(part.message)
            TextAction("Try again", Modifier.padding(horizontal = 4.dp), retry)
        }
        is Part.Ready -> content(part.value)
    }
}

@Composable
private fun Note(text: String) = Text(text, Modifier.padding(horizontal = 12.dp, vertical = 8.dp), style = LocalFonts.current.sans(14, Palette.Text2))

@Composable
private fun BoxScope.Stage(model: AppModel, wide: Boolean, height: Dp) {
    val open = model.selected
    val shift = if (wide) DpOffset(PANEL / 2, 0.dp) else DpOffset(0.dp, height * SHEET / 2)
    PlaneMapView(model, shift, Modifier.fillMaxSize())

    val sheet = if (open != null && !wide) height * SHEET else 0.dp
    val side = if (open != null && wide) PANEL else 0.dp
    Box(Modifier.fillMaxSize().padding(end = side, bottom = sheet)) {
        if (open == null || wide) {
            AreaCard(model, if (wide) Modifier.padding(12.dp).width(304.dp) else Modifier.padding(12.dp).fillMaxWidth())
            // On a phone held sideways the card and the tools do not fit above each other.
            val corner = if (height < 460.dp) Alignment.BottomEnd else Alignment.BottomStart
            Tools(model, Modifier.align(corner).padding(start = 12.dp, end = 12.dp, bottom = 28.dp))
        }
        Text(
            "OpenFreeMap © OpenMapTiles Data from OpenStreetMap",
            Modifier.align(Alignment.BottomEnd).background(Palette.Surface.copy(alpha = 0.75f)).clickable(onClickLabel = "Open data and sources") { model.info = Info.SOURCES }
                .padding(horizontal = 6.dp, vertical = 3.dp),
            style = LocalFonts.current.sans(11, Palette.Text2),
        )
    }
    if (open != null) {
        if (wide) DetailsPanel(model, open, false, Modifier.align(Alignment.CenterEnd).width(PANEL).fillMaxHeight())
        else DetailsPanel(model, open, true, Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(height * SHEET))
    }
    model.toast?.let { Toast(it, Modifier.align(Alignment.BottomCenter).padding(start = 16.dp, end = 16.dp, bottom = 32.dp)) }
}

@Composable
fun Toast(text: String, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(8.dp)
    Text(
        text,
        modifier.background(Palette.Hover, shape).border(1.dp, Palette.Line, shape).padding(horizontal = 14.dp, vertical = 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
        style = LocalFonts.current.sans(13),
    )
}

@Composable
private fun AreaCard(model: AppModel, modifier: Modifier) {
    val fonts = LocalFonts.current
    val shape = RoundedCornerShape(14.dp)
    Column(modifier.background(Palette.Surface.copy(alpha = 0.94f), shape).border(1.dp, Palette.Line, shape).padding(12.dp)) {
        Row {
            val count = if (model.lastSuccess == null) "—" else formatNumber(model.aircraft.count(model.filter::shows).toDouble())
            Text(count, Modifier.alignByBaseline(), style = fonts.mono(24, medium = true, line = 30))
            Spacer(Modifier.width(8.dp))
            Text("aircraft in this area", Modifier.alignByBaseline(), style = fonts.sans(13, Palette.Text2))
        }
        model.status?.let { Text(it, Modifier.padding(top = 4.dp).semantics { liveRegion = LiveRegionMode.Polite }, style = fonts.sans(13, Palette.Text2)) }
        Row(Modifier.padding(top = 10.dp).fillMaxWidth().background(Palette.Deep, RoundedCornerShape(10.dp)).padding(4.dp).selectableGroup()) {
            for (filter in Filter.entries) {
                val active = model.filter == filter
                Box(
                    Modifier.weight(1f).clip(RoundedCornerShape(6.dp)).background(if (active) Palette.Hover else Color.Transparent)
                        .selectable(active, role = Role.RadioButton) { model.filter = filter }.heightIn(min = 40.dp).padding(horizontal = 4.dp),
                    Alignment.Center,
                ) { Text(filter.label, style = fonts.sans(13, if (active) Palette.Text else Palette.Text2, medium = active), maxLines = 1) }
            }
        }
        Text("Altitude, ft", Modifier.padding(top = 10.dp, bottom = 4.dp), style = fonts.sans(12, Palette.Text2))
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            for ((band, label) in LEGEND) Column(Modifier.weight(1f)) {
                Box(Modifier.fillMaxWidth().height(4.dp).background(Palette.altitude(band), RoundedCornerShape(2.dp)))
                Text(label, Modifier.padding(top = 4.dp), style = fonts.sans(12, Palette.Text2), maxLines = 1)
            }
        }
    }
}

private val LEGEND = listOf(Band.GROUND to "Ground", Band.LOW to "0–10k", Band.MID to "10–20k", Band.HIGH to "20–30k", Band.CRUISE to "30k+")

@Composable
private fun Tools(model: AppModel, modifier: Modifier) {
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) model.locate() else model.say("Location permission was unavailable.")
    }
    val shape = RoundedCornerShape(12.dp)
    Column(modifier.background(Palette.Surface.copy(alpha = 0.94f), shape).border(1.dp, Palette.Line, shape)) {
        IconAction(Icons.Plus, "Zoom in") { model.zoom(1.0) }
        IconAction(Icons.Minus, "Zoom out") { model.zoom(-1.0) }
        // If it is already granted, Android answers at once without asking.
        IconAction(Icons.Locate, "Go to my location") { ask.launch(Manifest.permission.ACCESS_COARSE_LOCATION) }
        IconAction(Icons.Home, "Reset the view") { model.goHome() }
    }
}

@Composable
private fun Footer(model: AppModel, wide: Boolean) {
    val small = LocalFonts.current.sans(12, Palette.Text2)
    val coverage = if (model.tilesLoading) "Coverage depends on community receivers" else "Map images are not loading"
    Row(Modifier.fillMaxWidth().padding(start = 14.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(6.dp).background(if (model.failing || model.lastSuccess == null) Palette.Accent else Palette.Good, CircleShape))
        Spacer(Modifier.width(8.dp))
        Column(Modifier.weight(1f)) {
            Text(model.freshness, style = small.copy(color = Palette.Text), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(if (wide || model.tilesLoading) model.countdown else coverage, style = small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (wide) Text(coverage, style = small)
        TextAction("Data and sources") { model.info = Info.SOURCES }
    }
}

@Composable
fun IconAction(icon: ImageVector, label: String, modifier: Modifier = Modifier, tint: Color = Palette.Text2, onClick: () -> Unit) {
    Box(modifier.size(48.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button, onClick = onClick), Alignment.Center) {
        Icon(icon, label, Modifier.size(20.dp), tint = tint)
    }
}

@Composable
fun TextAction(label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 8.dp), Alignment.Center) {
        Text(label, style = LocalFonts.current.sans(13, Palette.Accent, medium = true))
    }
}

fun Context.copy(label: String, text: String, model: AppModel) {
    getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(label, text))
    // From Android 13 the system confirms copies itself.
    if (Build.VERSION.SDK_INT < 33) model.say("$label copied")
}
