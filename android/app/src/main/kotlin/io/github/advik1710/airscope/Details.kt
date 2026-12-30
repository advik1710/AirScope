package io.github.advik1710.airscope

import androidx.compose.animation.core.animate
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlin.math.roundToInt
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement

private val pretty = Json { prettyPrint = true }

@Composable
fun DetailsPanel(model: AppModel, aircraft: Aircraft, sheet: Boolean, modifier: Modifier) {
    val fonts = LocalFonts.current
    val context = LocalContext.current
    val density = LocalDensity.current
    var drag by remember { mutableFloatStateOf(0f) }
    val pull = if (!sheet) Modifier else Modifier.draggable(
        rememberDraggableState { drag = (drag + it).coerceAtLeast(0f) },
        Orientation.Vertical,
        onDragStopped = { speed ->
            val far = with(density) { drag > 120.dp.toPx() || speed > 1200.dp.toPx() }
            if (far) model.clearSelection() else animate(drag, 0f) { value, _ -> drag = value }
        },
    )
    val shape = if (sheet) RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp) else RoundedCornerShape(0.dp)
    // The empty click keeps taps on the panel from reaching the map behind it.
    Column(
        modifier.offset { IntOffset(0, drag.roundToInt()) }.clip(shape).background(Palette.Surface).border(1.dp, Palette.Line, shape)
            .clickable(interactionSource = null, indication = null) {},
    ) {
        Column(pull) {
            if (sheet) Box(Modifier.align(Alignment.CenterHorizontally).padding(top = 8.dp).size(32.dp, 4.dp).background(Palette.Text3, CircleShape))
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Aircraft details", Modifier.weight(1f).semantics { heading() }, style = fonts.sans(14, medium = true))
                IconAction(Icons.Close, "Close aircraft details") { model.clearSelection() }
            }
        }
        val scroll = rememberScrollState()
        LaunchedEffect(aircraft.hex) { scroll.scrollTo(0) }
        Column(Modifier.weight(1f).verticalScroll(scroll).padding(horizontal = 16.dp)) {
            // The sheet is short, so the callsign and route come before the photo.
            if (!sheet) PhotoFrame(model.photo, aircraft, 3f / 2)
            Strip(aircraft)
            Route(model.leg, model.routeLoading)
            if (sheet) {
                Spacer(Modifier.height(16.dp))
                PhotoFrame(model.photo, aircraft, 16f / 9)
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("ICAO24", Modifier.weight(1f), style = fonts.sans(13, Palette.Text2))
                Text(aircraft.hex.uppercase(), style = fonts.mono(14))
                IconAction(Icons.Copy, "Copy ICAO24") { context.copy("ICAO24", aircraft.hex.uppercase(), model) }
            }
            val description = remember(aircraft.raw) { describeAircraft(aircraft.raw) }
            for (section in description.sections) {
                Text(section.title, Modifier.padding(top = 16.dp, bottom = 4.dp).semantics { heading() }, style = fonts.sans(13, medium = true))
                for (row in section.rows) Reading(row)
            }
            if (description.missing.isNotEmpty()) Missing(description.missing, aircraft.hex)
            TextAction("Copy raw data", Modifier.offset(x = (-8).dp).padding(bottom = 8.dp)) {
                context.copy("Raw data", pretty.encodeToString(JsonElement.serializer(), aircraft.raw), model)
            }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.Line))
        Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
            Row(Modifier.fillMaxWidth().padding(bottom = 8.dp), Arrangement.SpaceBetween) {
                Text("ADS-B community network", style = fonts.sans(12, Palette.Text2))
                Text(formatAge(aircraft.age(model.now)), style = fonts.sans(12, Palette.Text2))
            }
            PrimaryButton("Center on aircraft", Modifier.fillMaxWidth(), icon = true) { model.centerSelected() }
        }
    }
}

@Composable
private fun PhotoFrame(state: PhotoState, aircraft: Aircraft, ratio: Float) {
    val fonts = LocalFonts.current
    val links = LocalUriHandler.current
    val style = fonts.sans(12, Palette.Text2)
    Box(Modifier.fillMaxWidth().aspectRatio(ratio).clip(RoundedCornerShape(8.dp)).background(Palette.Raised), Alignment.Center) {
        val image = when (state) {
            is PhotoState.Exact -> state.image
            is PhotoState.SameType -> state.image
            else -> null
        }
        if (image == null) {
            Icon(Icons.Plane, null, Modifier.size(48.dp), tint = Palette.Line)
        } else {
            val link = (state as? PhotoState.Exact)?.photo?.link
            val name = if (state is PhotoState.SameType) state.photo.caption else "Photo of ${aircraft.displayName}"
            val open = if (link == null) Modifier else Modifier.clickable(onClickLabel = "Open the photo page") { links.openUri(link) }
            Image(image, name, Modifier.fillMaxSize().then(open), contentScale = ContentScale.Crop)
        }
    }
    val caption = when (state) {
        PhotoState.Loading -> AnnotatedString("Looking for a photo")
        PhotoState.None -> AnnotatedString("No photo available")
        is PhotoState.Exact -> buildAnnotatedString { link("Photo: ${state.photo.author}, Planespotters.net", state.photo.link) }
        is PhotoState.SameType -> buildAnnotatedString {
            append("${state.photo.caption}\nPhoto: ")
            link(state.photo.author, state.photo.source)
            append(", ")
            link(state.photo.license, state.photo.licenseUrl)
        }
    }
    Text(caption, Modifier.padding(top = 6.dp, bottom = 12.dp), style = style)
}

@Composable
private fun Strip(aircraft: Aircraft) {
    val fonts = LocalFonts.current
    val shape = RoundedCornerShape(4.dp)
    @Composable
    fun Cell(label: String, value: String, modifier: Modifier, style: TextStyle = fonts.mono(14, Palette.Ink, medium = true)) {
        Column(modifier.padding(horizontal = 10.dp, vertical = 8.dp)) {
            Text(label, style = fonts.sans(12, Palette.Ink2))
            Text(value, style = style)
        }
    }
    @Composable
    fun Divider() = Box(Modifier.width(1.dp).fillMaxHeight().background(Palette.PaperLine))
    Column(Modifier.fillMaxWidth().background(Palette.Paper, shape)) {
        Row(Modifier.height(IntrinsicSize.Min)) {
            Cell("Callsign", aircraft.callsign.ifEmpty { "No callsign" }, Modifier.weight(2f), fonts.mono(20, Palette.Ink, medium = true, line = 26))
            Divider()
            Cell("Altitude", aircraft.altitudeText, Modifier.weight(1f))
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.PaperLine))
        Row(Modifier.height(IntrinsicSize.Min)) {
            Cell("Registration", aircraft.registration.ifEmpty { "Unknown" }, Modifier.weight(1f))
            Divider()
            Cell("Type", aircraft.type.ifEmpty { "Unknown" }, Modifier.weight(1f))
            Divider()
            val color = if (isEmergency(aircraft.raw)) Palette.Emergency else Palette.Ink
            Cell("Squawk", aircraft.squawk.ifEmpty { "Unknown" }, Modifier.weight(1f), fonts.mono(14, color, medium = true))
        }
    }
}

@Composable
private fun Route(leg: Leg?, loading: Boolean) {
    val fonts = LocalFonts.current
    @Composable
    fun End(label: String, stop: Stop, modifier: Modifier) {
        Column(modifier.semantics(mergeDescendants = true) {}.padding(horizontal = 10.dp, vertical = 8.dp)) {
            Text(label, style = fonts.sans(12, Palette.Ink2))
            Text(stop.code, style = fonts.mono(20, Palette.Ink, medium = true, line = 26))
            Text(stop.name, style = fonts.sans(12, Palette.Ink2, line = 16))
        }
    }
    if (leg != null) Row(Modifier.padding(top = 8.dp).fillMaxWidth().background(Palette.Paper, RoundedCornerShape(4.dp)).height(IntrinsicSize.Min)) {
        End("From", leg.from, Modifier.weight(1f))
        Box(Modifier.width(1.dp).fillMaxHeight().background(Palette.PaperLine))
        End("To", leg.to, Modifier.weight(1f))
    }
    val note = when {
        loading -> "Looking for a route"
        leg != null -> "Looked up from the callsign, so it may be wrong"
        else -> "No route found"
    }
    Text(note, Modifier.padding(top = 8.dp), style = fonts.sans(12, Palette.Text2))
}

@Composable
private fun Reading(row: Reading) {
    val fonts = LocalFonts.current
    Column(Modifier.semantics(mergeDescendants = true) {}) {
        Row(Modifier.fillMaxWidth().heightIn(min = 34.dp).padding(vertical = 6.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            Text(row.label, Modifier.weight(1f), style = fonts.sans(13, Palette.Text2, line = 18))
            Text(row.value, Modifier.weight(1f), style = fonts.mono(13, line = 18), textAlign = TextAlign.End)
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.Line))
    }
}

@Composable
private fun Missing(names: List<String>, hex: String) {
    var open by remember(hex) { mutableStateOf(false) }
    val count = "${names.size} ${if (names.size == 1) "field" else "fields"} not received"
    TextAction(if (open) "Hide $count" else "Show $count", Modifier.offset(x = (-8).dp).padding(top = 8.dp)) { open = !open }
    if (open) Text(names.joinToString(", "), style = LocalFonts.current.sans(13, Palette.Text2))
}

@Composable
private fun PrimaryButton(label: String, modifier: Modifier = Modifier, icon: Boolean = false, onClick: () -> Unit) {
    Row(
        modifier.clip(RoundedCornerShape(8.dp)).background(Palette.Accent).clickable(role = Role.Button, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 16.dp),
        Arrangement.Center, Alignment.CenterVertically,
    ) {
        if (icon) {
            Icon(Icons.Center, null, Modifier.size(18.dp), tint = Palette.OnAccent)
            Spacer(Modifier.width(8.dp))
        }
        Text(label, style = LocalFonts.current.sans(14, Palette.OnAccent, medium = true))
    }
}

@Composable
private fun SecondaryButton(label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(8.dp)
    Box(
        modifier.clip(shape).border(1.dp, Palette.Line, shape).clickable(role = Role.Button, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 16.dp),
        Alignment.Center,
    ) { Text(label, style = LocalFonts.current.sans(14, medium = true)) }
}

internal fun AnnotatedString.Builder.link(label: String, url: String) {
    val style = TextLinkStyles(SpanStyle(Palette.Text, textDecoration = TextDecoration.Underline))
    withLink(LinkAnnotation.Url(url, style)) { append(label) }
}

@Composable
fun InfoDialog(model: AppModel, info: Info) {
    val fonts = LocalFonts.current
    val shape = RoundedCornerShape(16.dp)
    val close = { model.info = null }
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false)) {
        Column(Modifier.padding(16.dp).widthIn(max = 520.dp).fillMaxWidth().clip(shape).background(Palette.Raised).border(1.dp, Palette.Line, shape)) {
            Row(Modifier.padding(start = 20.dp, end = 8.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(info.title, Modifier.weight(1f).semantics { heading() }, style = fonts.sans(20, medium = true))
                IconAction(Icons.Close, "Close", onClick = close)
            }
            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 20.dp)) {
                when (info) {
                    Info.ABOUT -> About()
                    Info.SOURCES -> Sources()
                    Info.SETTINGS -> {
                        SettingsForm(model)
                        Updates(model)
                    }
                }
                // Messages on the map would be hidden behind this dialog.
                model.toast?.let { Toast(it, Modifier.padding(top = 4.dp)) }
            }
        }
    }
}

@Composable
private fun Block(title: String?, text: String, vararg links: Pair<String, String>) {
    val fonts = LocalFonts.current
    if (title != null) Text(title, Modifier.padding(bottom = 2.dp).semantics { heading() }, style = fonts.sans(14, medium = true))
    val body = buildAnnotatedString {
        append(text)
        links.forEachIndexed { index, (label, url) ->
            append(if (index == 0) "\n" else "   ")
            link(label, url)
        }
    }
    Text(body, Modifier.padding(bottom = 14.dp), style = fonts.sans(14, Palette.Text2, line = 22))
}

@Composable
private fun SettingsForm(model: AppModel) {
    val fonts = LocalFonts.current
    var address by rememberSaveable { mutableStateOf(model.worker) }
    val shape = RoundedCornerShape(8.dp)
    Block(null, "You can send aircraft requests through your own Cloudflare Worker. Leave this blank to use the default connection.")
    Text("Cloudflare Worker URL", Modifier.padding(bottom = 6.dp), style = fonts.sans(13))
    BasicTextField(
        address, { address = it.take(300) }, singleLine = true, textStyle = fonts.sans(14), cursorBrush = SolidColor(Palette.Accent),
        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri),
        modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Cloudflare Worker URL" },
    ) { field ->
        Box(Modifier.background(Palette.Deep, shape).border(1.dp, Palette.Line, shape).heightIn(min = 48.dp).padding(horizontal = 12.dp), Alignment.CenterStart) {
            if (address.isEmpty()) Text("https://airscope-api.example.workers.dev", style = fonts.sans(14, Palette.Text3), maxLines = 1)
            field()
        }
    }
    PrimaryButton("Save connection", Modifier.padding(vertical = 14.dp)) { if (model.saveWorker(address)) model.info = null }
    Block(null, "Setup instructions are in the repository README.", "Source code" to "https://github.com/advik1710/AirScope")
}

@Composable
private fun Updates(model: AppModel) {
    Block("Updates", "You have version ${BuildConfig.VERSION_NAME}. Checking asks GitHub for the latest release.")
    SecondaryButton("Check for updates", Modifier.padding(bottom = 14.dp), model::checkForUpdates)
    // Screen readers announce the answer when it arrives.
    Box(Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
        when (val update = model.update) {
            UpdateState.Idle -> {}
            UpdateState.Checking -> Block(null, "Checking for updates")
            UpdateState.Current -> Block(null, "You have the latest version.")
            UpdateState.Failed -> Block(null, "Could not check for updates. Try again later.")
            is UpdateState.Newer -> Block(
                null, "Version ${update.version} is available. Download it, then open the file to install it.",
                "Download" to update.url, "What's new" to "$RELEASES/latest",
            )
        }
    }
}

// The website and the Windows app show the same text, apart from what differs in how each one connects.
@Composable
private fun About() {
    Block(null, "AirScope is a free, ad-free, open-source view of aircraft positions reported by a global community of radio receivers.")
    Block(null, "Coverage is not complete or guaranteed. Aircraft may be missing, delayed or have fields unavailable. Do not use it for navigation or safety decisions.")
    Block("Licenses", "AirScope code is MIT licensed. The IBM Plex fonts use the SIL Open Font License 1.1. Interface icons are from Lucide, under the ISC license.", "Source code" to "https://github.com/advik1710/AirScope", "Font license" to "https://github.com/IBM/plex/blob/master/LICENSE.txt", "Lucide" to "https://lucide.dev/")
    Block(null, "The map is drawn by MapLibre Native, under the BSD 2-Clause license.", "MapLibre" to "https://github.com/maplibre/maplibre-native")
    Block(null, "Version ${BuildConfig.VERSION_NAME}")
}

@Composable
private fun Sources() {
    Block("Aircraft data", "ADS-B and Mode S reports gathered by volunteer receivers, under the Open Database License 1.0. The center of the map, or what you search for, is sent to adsb.lol, directly or through your own Cloudflare Worker.", "adsb.lol" to "https://www.adsb.lol/docs/open-data/api", "ODbL 1.0" to "https://opendatacommons.org/licenses/odbl/1-0/")
    Block("Map", "Map tiles from OpenFreeMap in the OpenMapTiles format, with data from OpenStreetMap contributors.", "OpenFreeMap" to "https://openfreemap.org", "OpenMapTiles" to "https://www.openmaptiles.org/", "OpenStreetMap" to "https://www.openstreetmap.org/copyright")
    Block("Photos", "Opening an aircraft sends its registration or ICAO24 code to Planespotters.net to look for a photo. If there is none, a built-in photo of the type in its manufacturer's livery is shown.", "Planespotters.net" to "https://www.planespotters.net/", "Built-in photo credits" to "https://github.com/advik1710/AirScope/blob/main/assets/aircraft/CREDITS.md")
    Block("Routes and airports", "Opening an aircraft sends its callsign to adsb.lol to look up its route. Routes are listed by callsign, not sent by the aircraft, so they can be missing or wrong. A route that does not fit the aircraft's position is not shown. Airport pins come from OurAirports, which is in the public domain. Searching for a route sends the callsigns listed for it to adsb.lol, and sends the two airports to a Cloudflare Worker, which gets the timetable from AeroDataBox. The list of routes is loaded from GitHub Pages.", "Route data" to "https://github.com/vradarserver/standing-data", "OurAirports" to "https://ourairports.com/data/", "AeroDataBox" to "https://aerodatabox.com/")
    Block("Privacy", "There is no account and no tracking. AirScope saves only your Worker address, on this phone. Each service sees your IP address, as any website does.")
}
