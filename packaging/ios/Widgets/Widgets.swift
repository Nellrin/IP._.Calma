import AppIntents
import SwiftUI
import WidgetKit

@main
struct Widgets: WidgetBundle {
    var body: some Widget {
        RingWidget()
        TasksWidget()
        WeekWidget()
        MonthWidget()
        CountWidget()
        FactWidget()
    }
}

// MARK: - What Rust answers

struct Look: Decodable {
    let bg, text, muted, warn, line: UInt32
}

struct Row: Decodable, Identifiable {
    let id: Int
    let title, when: String
    let color: UInt32
    let done, late: Bool
}

struct TaskList: Decodable {
    let look: Look
    let rows: [Row]
}

struct Fact: Decodable {
    let look: Look
    let label, value, detail: String
}

func read<T: Decodable>(_ what: String) -> T? {
    try? JSONDecoder().decode(T.self, from: Core.ask(what))
}

extension Color {
    init(argb: UInt32) {
        let part = { (shift: UInt32) in Double(argb >> shift & 0xFF) / 255 }
        self.init(red: part(16), green: part(8), blue: part(0))
    }
}

// MARK: - When they change

struct Moment: TimelineEntry {
    let date: Date
}

/// Every hour on the hour, midnight included; the app and the ticks refresh them at once.
struct Hourly: TimelineProvider {
    func placeholder(in context: Context) -> Moment { Moment(date: .now) }

    func getSnapshot(in context: Context, completion: @escaping (Moment) -> Void) {
        completion(Moment(date: .now))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<Moment>) -> Void) {
        let hour = Calendar.current.dateInterval(of: .hour, for: .now)?.end
        let next = hour ?? .now.addingTimeInterval(3600)
        completion(Timeline(entries: [Moment(date: .now)], policy: .after(next)))
    }
}

// MARK: - Pictures

struct Picture: View {
    let what: String
    @Environment(\.displayScale) private var scale

    var body: some View {
        let words = String(decoding: Core.ask(what, ["words": true]), as: UTF8.self)
        GeometryReader { space in
            let size = ["w": space.size.width, "h": space.size.height, "scale": scale]
            let png = Core.ask(what, size.mapValues { Double($0) })
            if let image = UIImage(data: png) {
                Image(uiImage: image)
                    .resizable()
                    .accessibilityLabel(words)
            }
        }
        .containerBackground(for: .widget) { Background() }
    }
}

struct Background: View {
    var body: some View {
        let list: TaskList? = read("list")
        Color(argb: list?.look.bg ?? 0xFF1C2E22)
    }
}

func picture(
    _ what: String, _ name: LocalizedStringKey, _ about: LocalizedStringKey,
    _ families: [WidgetFamily]
) -> some WidgetConfiguration {
    StaticConfiguration(kind: what, provider: Hourly()) { _ in Picture(what: what) }
        .configurationDisplayName(name)
        .description(about)
        .supportedFamilies(families)
        .contentMarginsDisabled()
}

struct RingWidget: Widget {
    var body: some WidgetConfiguration {
        picture("ring", "Tasks by tag", "A wheel of what is left to do, with one slice per tag",
                [.systemSmall])
    }
}

struct WeekWidget: Widget {
    var body: some WidgetConfiguration {
        picture("week", "Next 7 days", "How many tasks each of the next days has", [.systemMedium])
    }
}

struct MonthWidget: Widget {
    var body: some WidgetConfiguration {
        picture("month", "This month", "How many tasks each day of the month has",
                [.systemMedium, .systemLarge])
    }
}

/// The closest that iOS has to 1×1 is the circle of the Lock Screen.
struct CountWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "count", provider: Hourly()) { _ in Count() }
            .configurationDisplayName("Tasks today")
            .description("The number of tasks left today")
            .supportedFamilies([.accessoryCircular, .systemSmall])
            .contentMarginsDisabled()
    }
}

struct Count: View {
    @Environment(\.widgetFamily) private var family

    var body: some View {
        if family == .accessoryCircular {
            let words = String(decoding: Core.ask("count", ["words": true]), as: UTF8.self)
            ZStack {
                AccessoryWidgetBackground()
                Text(String(words.prefix(while: \.isNumber)))
                    .font(.title.bold())
                    .minimumScaleFactor(0.5)
                    .accessibilityLabel(words)
            }
            .containerBackground(for: .widget) { Color.clear }
        } else {
            Picture(what: "count")
        }
    }
}

// MARK: - A figure of Wrapped

struct FactWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "fact", provider: Hourly()) { _ in FactView() }
            .configurationDisplayName("From Wrapped")
            .description("One of the good figures of your year")
            .supportedFamilies([.systemSmall])
    }
}

struct FactView: View {
    var body: some View {
        if let fact: Fact = read("fact") {
            VStack(alignment: .leading, spacing: 4) {
                Text(fact.label)
                    .font(.footnote)
                    .foregroundStyle(Color(argb: fact.look.muted))
                Text(fact.value)
                    .font(.system(.largeTitle, design: .rounded).bold())
                    .minimumScaleFactor(0.4)
                    .lineLimit(2)
                    .frame(maxHeight: .infinity)
                    .foregroundStyle(Color(argb: fact.look.text))
                Text(fact.detail)
                    .font(.footnote)
                    .lineLimit(2)
                    .foregroundStyle(Color(argb: fact.look.muted))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            .containerBackground(for: .widget) { Color(argb: fact.look.bg) }
        }
    }
}

// MARK: - The list

struct Tick: AppIntent {
    static let title: LocalizedStringResource = "Tick a task"
    static let isDiscoverable = false

    @Parameter(title: "Task") var task: Int

    init() {}

    init(task: Int) {
        self.task = task
    }

    func perform() async throws -> some IntentResult {
        _ = Core.ask("tick", ["id": task])
        WidgetCenter.shared.reloadAllTimelines()
        return .result()
    }
}

struct TasksWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "tasks", provider: Hourly()) { _ in TasksView() }
            .configurationDisplayName("To-do list")
            .description("Tasks in order of deadline, which you can tick")
            .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
            .contentMarginsDisabled()
    }
}

struct TasksView: View {
    /// iOS widgets do not scroll, so only the rows that fit are shown.
    private let row: CGFloat = 44

    var body: some View {
        if let list: TaskList = read("list") {
            GeometryReader { space in
                let rows = Array(list.rows.prefix(max(1, Int((space.size.height - 12) / row))))
                if rows.isEmpty {
                    Text("Nothing to do")
                        .font(.footnote)
                        .foregroundStyle(Color(argb: list.look.muted))
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                VStack(spacing: 0) {
                    ForEach(rows) { item in
                        TaskRow(item: item, look: list.look, first: item.id == rows.first?.id,
                                last: item.id == rows.last?.id)
                            .frame(height: row)
                    }
                }
                .padding(.vertical, 6)
            }
            .containerBackground(for: .widget) { Color(argb: list.look.bg) }
        }
    }
}

struct TaskRow: View {
    let item: Row
    let look: Look
    let first, last: Bool

    var body: some View {
        HStack(spacing: 0) {
            Button(intent: Tick(task: item.id)) {
                ZStack {
                    // The line joins the circles, so it has no loose ends.
                    VStack(spacing: 26) {
                        Rectangle().opacity(first ? 0 : 1)
                        Rectangle().opacity(last ? 0 : 1)
                    }
                    .frame(width: 2)
                    .foregroundStyle(Color(argb: look.line))
                    Image(systemName: item.done ? "checkmark.circle" : "circle")
                        .font(.system(size: 19, weight: .medium))
                        .foregroundStyle(Color(argb: item.color))
                }
                .frame(width: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(item.done ? "Completed: \(item.title)" : "Still to do: \(item.title)")
            VStack(alignment: .leading, spacing: 1) {
                Text(item.title)
                    .font(.footnote)
                    .strikethrough(item.done)
                    .foregroundStyle(Color(argb: item.done ? look.muted : look.text))
                Text(item.when)
                    .font(.caption2)
                    .foregroundStyle(Color(argb: item.late ? look.warn : look.muted))
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.trailing, 10)
    }
}
