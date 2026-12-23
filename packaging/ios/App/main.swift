import UIKit
import WidgetKit

// The app itself is the same Rust code as on the other systems (src/app.rs).
let center = NotificationCenter.default
center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { _ in
    calma_focused() // a widget may have ticked a task
}
center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { _ in
    WidgetCenter.shared.reloadAllTimelines()
}
calma_start(Core.folder.path)
