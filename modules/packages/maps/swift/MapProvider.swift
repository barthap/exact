import ExactAppModules
import MapKit

import enum ExactModules.ModuleCallError

final class ExactMapsModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [MapInstance.tag: MapInstance.factory { _, events in MapInstance(events: events) }]
  }
}

final class MapInstance: ExactMaps_Map {
  private let surface = MapSurface(frame: .zero)

  override var view: ExactNativeView { surface }

  override func update(_ props: Props) throws {
    let center = props.center
    guard (-90...90).contains(center.latitude), (-180...180).contains(center.longitude) else {
      throw ModuleCallError.invalidArgument(
        field: "center", detail: "Use degrees within latitude ±90 and longitude ±180.")
    }
    guard (0...22).contains(props.zoom) else {
      throw ModuleCallError.invalidArgument(field: "zoom", detail: "Use a zoom from 0 to 22.")
    }
    surface.owner = self
    surface.request(center, zoom: props.zoom)
  }

  override func destroy() {
    surface.owner = nil
    surface.map.delegate = nil
  }
}

private final class MapSurface: ExactNativeView, MKMapViewDelegate {
  weak var owner: MapInstance?
  let map = MKMapView(frame: .zero)
  private var requested: (MapCenter, Double)?
  private var last: MapRegion?
  private var pending = false
  private static let world = MKMapRect.world.size.width

  func request(_ center: MapCenter, zoom: Double) {
    if requested?.0 == center && requested?.1 == zoom { return }
    requested = (center, zoom)
    pending = true
    placeMap()
  }

  #if os(macOS)
    override func layout() {
      super.layout()
      placeMap()
    }
  #else
    override func layoutSubviews() {
      super.layoutSubviews()
      placeMap()
    }
  #endif

  private func placeMap() {
    guard owner != nil, let (center, zoom) = requested, !bounds.isEmpty else { return }
    if map.superview == nil {
      map.isPitchEnabled = false
      map.isRotateEnabled = false
      addSubview(map)
    }
    if map.frame != bounds { map.frame = bounds }
    guard pending else { return }
    pending = false
    map.delegate = self
    if last?.center == center && last?.zoom == zoom { return }

    // MapLibre zoom zero spans the world in 512 logical points.
    let scale = Self.world / (512 * exp2(zoom))
    let width = bounds.width * scale
    let height = bounds.height * scale
    let point = MKMapPoint(
      CLLocationCoordinate2D(latitude: center.latitude, longitude: center.longitude))
    let rect = MKMapRect(
      x: point.x - width / 2, y: point.y - height / 2, width: width, height: height)
    map.setVisibleMapRect(rect, animated: false)
  }

  func mapView(_ mapView: MKMapView, regionDidChangeAnimated animated: Bool) {
    guard let owner, !pending, !map.bounds.isEmpty else { return }
    let rect = map.visibleMapRect
    guard !rect.isEmpty, rect.size.width.isFinite else { return }
    let center = map.centerCoordinate
    let zoom = log2(Self.world * map.bounds.width / (512 * rect.size.width))
    let north = MKMapPoint(x: rect.midX, y: max(0, rect.minY)).coordinate.latitude
    let south = MKMapPoint(x: rect.midX, y: min(Self.world, rect.maxY)).coordinate.latitude
    func longitude(_ x: Double) -> Double {
      let fraction = x / Self.world
      return (fraction - floor(fraction)) * 360 - 180
    }
    let full = rect.size.width >= Self.world
    let region = MapRegion(
      center: MapCenter(latitude: center.latitude, longitude: center.longitude),
      zoom: zoom,
      bounds: MapBounds(
        north: north, south: south, east: full ? 180 : longitude(rect.maxX),
        west: full ? -180 : longitude(rect.minX))
    )
    guard region != last else { return }
    do {
      try owner.emitOnregionchange(region)
      last = region
    } catch {
      NSLog("Cannot encode map region: %@", String(describing: error))
    }
  }
}
