package io.github.advik1710.airscope

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.os.SystemClock
import android.view.animation.LinearInterpolator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidPath
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlin.math.hypot
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.maplibre.android.MapLibre
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdate
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapLibreMapOptions
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.Property
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.layers.SymbolLayer
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.android.tile.TileOperation
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point

/** [shift] is how far left and up of the middle a centered aircraft must sit to stay clear of the details. */
@Composable
fun PlaneMapView(model: AppModel, shift: DpOffset, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val currentShift = rememberUpdatedState(shift)
    val map = remember { PlaneMap(context, model) { currentShift.value } }
    DisposableEffect(map, lifecycle) {
        val observer = LifecycleEventObserver { _, event -> map.follow(event) }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            map.close()
        }
    }
    LaunchedEffect(map) { map.run() }
    AndroidView(factory = { map.view }, modifier = modifier)
}

private class PlaneMap(private val context: Context, private val model: AppModel, private val shift: () -> DpOffset) {
    private val density = context.resources.displayMetrics.density
    private val densityDpi = context.resources.displayMetrics.densityDpi
    private val ready = CompletableDeferred<MapLibreMap>()
    private var source: GeoJsonSource? = null
    private var airports = emptyMap<String, GeoJsonSource>()
    private var planes = emptyList<Aircraft>()
    private var selected: String? = null
    private var drawn = emptyMap<String, Spot>()
    private var glider: ValueAnimator? = null
    private var started = false
    private var resumed = false
    private var closed = false

    val view: MapView

    init {
        MapLibre.getInstance(context.applicationContext)
        val options = MapLibreMapOptions.createFromAttributes(context)
            .camera(position(model.camera))
            .minZoomPreference(1.0).maxZoomPreference(15.0)
            .compassEnabled(false).logoEnabled(false).attributionEnabled(false)
            .rotateGesturesEnabled(false).tiltGesturesEnabled(false)
            .foregroundLoadColor(Palette.Surface.toArgb())
        view = MapView(context, options)
        view.contentDescription = "Live aircraft map"
        view.onCreate(null)
        view.addOnTileActionListener { operation, _, _, _, _, _, _ ->
            // Called from the map's own threads.
            if (operation == TileOperation.Error) view.post { model.tilesLoading = false }
            if (operation == TileOperation.EndParse) view.post { model.tilesLoading = true }
        }
        view.getMapAsync { ready.complete(it) }
    }

    fun follow(event: Lifecycle.Event) {
        when (event) {
            Lifecycle.Event.ON_START -> { view.onStart(); started = true }
            Lifecycle.Event.ON_RESUME -> { view.onResume(); resumed = true }
            Lifecycle.Event.ON_PAUSE -> { view.onPause(); resumed = false }
            Lifecycle.Event.ON_STOP -> { view.onStop(); started = false }
            else -> Unit
        }
    }

    fun close() {
        closed = true
        glider?.cancel()
        source = null
        airports = emptyMap()
        if (resumed) view.onPause()
        if (started) view.onStop()
        view.onDestroy()
    }

    suspend fun run(): Unit = coroutineScope {
        val map = ready.await()
        val airportData = mutableMapOf<String, String>()
        suspend fun showAirports() {
            for ((name, zoom) in listOf(AIRPORTS to AirportSize.LARGE.zoom, AIRFIELDS to AirportSize.SMALL.zoom)) {
                if (map.cameraPosition.zoom < zoom || name !in airports) continue
                val data = airportData[name] ?: withContext(Dispatchers.Default) {
                    airportGeoJson(context.assets.open("$name.json").use { it.readBytes().decodeToString() })
                }
                airportData[name] = data
                // Each source is filled once. A new map style brings new, empty ones.
                airports[name]?.setGeoJson(data)
                airports = airports - name
            }
        }
        map.addOnCameraIdleListener {
            launch { showAirports() }
            val position = map.cameraPosition
            position.target?.let { model.cameraStopped(Area(it.latitude, wrapLongitude(it.longitude), position.zoom)) }
        }
        map.addOnMapClickListener { point ->
            val hit = nearest(map, point)
            if (hit != null) model.select(hit) else model.clearSelection()
            true
        }
        launch {
            snapshotFlow { model.mapStyle }.collect { style ->
                source = null
                airports = emptyMap()
                map.setStyle(Style.Builder().fromJson(style ?: BLANK_STYLE)) {
                    if (closed) return@setStyle
                    // The blank style has no font for the airport codes.
                    if (style != null) installAirports(it)
                    install(it)
                    launch { showAirports() }
                }
            }
        }
        launch {
            // Aircraft also change when a position grows old, not only when new data arrives.
            snapshotFlow { Triple(model.shown, model.selected?.hex, model.shown.count { stale(it, model.now) }) }.collect { (shown, hex, _) ->
                planes = shown
                selected = hex
                glide()
            }
        }
        launch { model.moves.collect { move(map, it) } }
    }

    private fun stale(aircraft: Aircraft, now: Long) = (aircraft.age(now) ?: 0.0) > STALE_SECONDS

    private fun nearest(map: MapLibreMap, tap: LatLng): String? {
        val finger = map.projection.toScreenLocation(tap)
        return drawn.mapValues { (_, spot) ->
            // The world repeats sideways, so measure to the copy next to the finger.
            val lon = tap.longitude + wrapLongitude(spot.lon - tap.longitude)
            val at = map.projection.toScreenLocation(LatLng(spot.lat, lon))
            hypot(at.x - finger.x, at.y - finger.y)
        }.minByOrNull { it.value }?.takeIf { it.value <= 22 * density }?.key
    }

    private fun move(map: MapLibreMap, move: Move) {
        when (move) {
            is Move.To -> go(map, CameraUpdateFactory.newCameraPosition(position(move.area)), move.millis)
            is Move.Zoom -> go(map, CameraUpdateFactory.zoomBy(move.by), 300)
            is Move.Center -> {
                val plane = model.shown.find { it.hex == move.hex } ?: return
                val zoom = maxOf(map.cameraPosition.zoom, move.zoom)
                val offset = shift()
                val center = centerFor(Spot(plane.lat, plane.lon), zoom, offset.x.value.toDouble(), offset.y.value.toDouble())
                go(map, CameraUpdateFactory.newCameraPosition(position(Area(center.lat, center.lon, zoom))), 850)
            }
        }
    }

    private fun go(map: MapLibreMap, update: CameraUpdate, millis: Int) {
        if (ValueAnimator.areAnimatorsEnabled()) map.animateCamera(update, millis) else map.moveCamera(update)
    }

    private fun position(area: Area) = CameraPosition.Builder().target(LatLng(area.lat, area.lon)).zoom(area.zoom).build()

    /** Aircraft glide to their new positions from wherever they are drawn now. */
    private fun glide() {
        glider?.cancel()
        val from = drawn
        val moving = planes.any { plane -> from[plane.hex]?.let { it != Spot(plane.lat, plane.lon) } == true }
        if (!moving || !ValueAnimator.areAnimatorsEnabled()) return draw(from, 1.0)
        var last = 0L
        glider = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 850
            interpolator = LinearInterpolator()
            addUpdateListener {
                val time = SystemClock.uptimeMillis()
                // Every redraw sends all aircraft to the map, so about 30 a second is enough.
                if (it.animatedFraction < 1f && time - last < 32) return@addUpdateListener
                last = time
                draw(from, it.animatedFraction.toDouble())
            }
            start()
        }
    }

    private fun draw(from: Map<String, Spot>, progress: Double) {
        drawn = planes.associate { plane ->
            val target = Spot(plane.lat, plane.lon)
            plane.hex to (from[plane.hex]?.let { glide(it, target, progress) } ?: target)
        }
        val target = source ?: return
        target.setGeoJson(FeatureCollection.fromFeatures(planes.map { plane ->
            val spot = drawn.getValue(plane.hex)
            val chosen = plane.hex == selected
            Feature.fromGeometry(Point.fromLngLat(spot.lon, spot.lat)).apply {
                addStringProperty("icon", if (chosen) SELECTED else plane.band.name)
                addNumberProperty("heading", plane.heading ?: 0.0)
                addNumberProperty("opacity", if (!chosen && stale(plane, model.now)) 0.45 else 1.0)
                addBooleanProperty("selected", chosen)
            }
        }))
    }

    private fun installAirports(style: Style) {
        style.addImage(PIN, pin())
        airports = listOf(AIRPORTS, AIRFIELDS).associateWith { GeoJsonSource(it) }
        airports.values.forEach(style::addSource)
        val code = Expression.get("code")
        // Larger airports are added last, so they are drawn on top.
        for (size in AirportSize.entries.reversed()) {
            val layer = SymbolLayer("airports-${size.name}", if (size == AirportSize.SMALL) AIRFIELDS else AIRPORTS)
            layer.minZoom = size.zoom
            style.addLayer(layer.withFilter(Expression.eq(Expression.get("size"), Expression.literal(size.ordinal))).withProperties(
                PropertyFactory.iconImage(PIN), PropertyFactory.iconAnchor(Property.ICON_ANCHOR_BOTTOM),
                PropertyFactory.iconAllowOverlap(true), PropertyFactory.iconIgnorePlacement(true),
                PropertyFactory.iconSize(if (size == AirportSize.SMALL) 0.75f else 1f),
                PropertyFactory.textField(Expression.step(
                    Expression.zoom(), code,
                    Expression.stop(AIRPORT_NAME_ZOOM, Expression.concat(code, Expression.literal("\n"), Expression.get("name"))),
                )),
                PropertyFactory.textFont(arrayOf("Noto Sans Regular")), PropertyFactory.textSize(11f),
                PropertyFactory.textAnchor(Property.TEXT_ANCHOR_TOP), PropertyFactory.textOffset(arrayOf(0f, 0.2f)),
                PropertyFactory.textMaxWidth(12f), PropertyFactory.textOptional(true),
                PropertyFactory.textColor(PIN_COLOR), PropertyFactory.textHaloColor(Palette.Deep.toArgb()), PropertyFactory.textHaloWidth(1.2f),
            ))
        }
    }

    /** A pin whose tip marks the airport, the same shape as on the website. */
    private fun pin(): Bitmap {
        val bitmap = Bitmap.createBitmap((16 * density).toInt(), (20 * density).toInt(), Bitmap.Config.ARGB_8888)
        bitmap.density = densityDpi
        val path = android.graphics.Path().apply {
            arcTo(RectF(2f, 2f, 14f, 14f), 153f, 234f)
            lineTo(8f, 19f)
            close()
        }
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeWidth = 2f; strokeJoin = Paint.Join.ROUND }
        Canvas(bitmap).apply {
            scale(this@PlaneMap.density, this@PlaneMap.density)
            drawPath(path, paint.apply { style = Paint.Style.STROKE; color = Palette.Deep.toArgb() })
            drawPath(path, paint.apply { style = Paint.Style.FILL; color = PIN_COLOR })
            drawCircle(8f, 8f, 2.25f, paint.apply { color = Palette.Deep.toArgb() })
        }
        return bitmap
    }

    private fun install(style: Style) {
        for (band in Band.entries) {
            val color = Palette.altitude(band).toArgb()
            style.addImage(band.name, if (band == Band.UNKNOWN) icon(Palette.Deep.toArgb(), color, 1.5f) else icon(color, Palette.Deep.toArgb(), 2f))
        }
        style.addImage(SELECTED, icon(Palette.Accent.toArgb(), Palette.Deep.toArgb(), 2f))
        val planeSource = GeoJsonSource(PLANES, FeatureCollection.fromFeatures(emptyList<Feature>()))
        style.addSource(planeSource)
        val isSelected = Expression.eq(Expression.get("selected"), Expression.literal(true))
        val common = arrayOf(
            PropertyFactory.iconImage(Expression.get("icon")),
            PropertyFactory.iconRotate(Expression.get("heading")),
            PropertyFactory.iconRotationAlignment(Property.ICON_ROTATION_ALIGNMENT_MAP),
            PropertyFactory.iconAllowOverlap(true),
            PropertyFactory.iconIgnorePlacement(true),
            PropertyFactory.iconOpacity(Expression.get("opacity")),
        )
        style.addLayer(SymbolLayer("planes", PLANES).withFilter(Expression.not(isSelected)).withProperties(
            *common,
            PropertyFactory.iconSize(Expression.step(
                Expression.zoom(), Expression.literal(0.5f),
                Expression.stop(4, 0.667f), Expression.stop(6, 0.833f), Expression.stop(8, 1f),
            )),
        ))
        style.addLayer(CircleLayer("ring", PLANES).withFilter(isSelected).withProperties(
            PropertyFactory.circleRadius(16f), PropertyFactory.circleOpacity(0f),
            PropertyFactory.circleStrokeColor(Palette.Accent.toArgb()), PropertyFactory.circleStrokeWidth(1.5f),
        ))
        style.addLayer(SymbolLayer("selected", PLANES).withFilter(isSelected).withProperties(*common, PropertyFactory.iconSize(0.833f)))
        source = planeSource
        draw(drawn, 1.0)
    }

    /** The plane at 24 dp, with room around it for the outline. */
    private fun icon(fill: Int, outline: Int, width: Float): Bitmap {
        val size = ((24 + 4) * density).toInt()
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        bitmap.density = densityDpi
        val path = PathParser().parsePathString(PLANE).toPath().asAndroidPath()
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeWidth = width; strokeJoin = Paint.Join.ROUND }
        Canvas(bitmap).apply {
            scale(this@PlaneMap.density, this@PlaneMap.density)
            translate(2f, 2f)
            drawPath(path, paint.apply { style = Paint.Style.STROKE; color = outline })
            drawPath(path, paint.apply { style = Paint.Style.FILL; color = fill })
        }
        return bitmap
    }

    private companion object {
        const val PLANES = "planes"
        const val SELECTED = "SELECTED"
        const val PIN = "airport-pin"
        const val PIN_COLOR = 0xFFD6D6DA.toInt()
    }
}
