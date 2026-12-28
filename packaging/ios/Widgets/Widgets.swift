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
    let light: Bool
    let bg, node, text, muted, late, accent: UInt32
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

/// The green of the app, with light from above.
struct Glass: View {
    let look: Look?

    var body: some View {
        let sheen = Color.white.opacity(look?.light == true ? 0.6 : 0.08)
        Color(argb: look?.bg ?? 0xFF0F2319)
            .overlay(LinearGradient(colors: [sheen, .clear], startPoint: .top, endPoint: .center))
    }
}

struct Background: View {
    var body: some View {
        let list: TaskList? = read("list")
        Glass(look: list?.look)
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
        picture("week", "Next 7 days",
                "The tasks of the next days, by hour and in the colours of their tags",
                [.systemMedium, .systemLarge])
    }
}

struct MonthWidget: Widget {
    var body: some WidgetConfiguration {
        picture("month", "This month",
                "The tasks of each day of the month, in the colours of their tags",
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
                Label(fact.label, systemImage: "trophy")
                    .font(.footnote.weight(.semibold))
                    .lineLimit(1)
                    .foregroundStyle(Color(argb: fact.look.accent))
                Text(fact.value)
                    .font(.system(size: 42, weight: .bold))
                    .tracking(-1.5)
                    .minimumScaleFactor(0.35)
                    .lineLimit(2)
                    .frame(maxHeight: .infinity, alignment: .bottom)
                    .foregroundStyle(Color(argb: fact.look.text))
                Text(fact.detail)
                    .font(.footnote)
                    .lineLimit(2)
                    .foregroundStyle(Color(argb: fact.look.muted))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            .containerBackground(for: .widget) { Glass(look: fact.look) }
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
    private let row: CGFloat = 48
    private let gap: CGFloat = 5

    var body: some View {
        if let list: TaskList = read("list") {
            GeometryReader { space in
                let room = Int((space.size.height - 16 + gap) / (row + gap))
                let rows = Array(list.rows.prefix(max(1, room)))
                if rows.isEmpty {
                    Text("Nothing to do")
                        .font(.footnote)
                        .foregroundStyle(Color(argb: list.look.muted))
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                VStack(spacing: gap) {
                    ForEach(Array(rows.enumerated()), id: \.element.id) { place, item in
                        let next = place + 1 < rows.count ? rows[place + 1].color : item.color
                        TaskRow(item: item, next: next, look: list.look, gap: gap)
                            .frame(height: row)
                    }
                }
                .padding(8)
            }
            .containerBackground(for: .widget) { Glass(look: list.look) }
        }
    }
}

/// One piece of glass, with the line in the colour of the task going on to the next one.
struct TaskRow: View {
    let item: Row
    let next: UInt32
    let look: Look
    let gap: CGFloat

    var body: some View {
        let tint = Color(argb: item.color)
        let edge = look.light ? Color(argb: look.accent).opacity(0.16) : .white.opacity(0.18)
        HStack(spacing: 0) {
            Button(intent: Tick(task: item.id)) {
                Circle()
                    .fill(item.done ? tint : Color(argb: look.node))
                    .strokeBorder(tint, lineWidth: 3)
                    .overlay {
                        if item.done {
                            Image(systemName: "checkmark")
                                .font(.system(size: 10, weight: .bold))
                                .foregroundStyle(Color(argb: look.node))
                        }
                    }
                    .frame(width: 20, height: 20)
                    .frame(width: 42)
                    .frame(maxHeight: .infinity)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(item.done ? "Completed: \(item.title)" : "Still to do: \(item.title)")
            VStack(alignment: .leading, spacing: 1) {
                Text(item.title)
                    .font(.footnote.weight(.semibold))
                    .strikethrough(item.done)
                    .foregroundStyle(
                        Color(argb: item.late ? look.late : item.done ? look.muted : look.text))
                Text(item.when)
                    .font(.caption2)
                    .foregroundStyle(Color(argb: item.late ? look.late : look.muted))
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.trailing, 8)
        .background {
            RoundedRectangle(cornerRadius: 15)
                .fill(.white.opacity(look.light ? 0.6 : 0.06))
                .strokeBorder(edge, lineWidth: 1)
        }
        .background(alignment: .bottomLeading) {
            LinearGradient(colors: [tint, Color(argb: next)], startPoint: .top, endPoint: .bottom)
                .frame(width: 2, height: gap)
                .offset(x: 20, y: gap)
        }
        .overlay(alignment: .leading) {
            // Above the glass and below the circle.
            VStack(spacing: 20) {
                tint
                tint
            }
            .frame(width: 2)
            .offset(x: 20)
            .allowsHitTesting(false)
        }
    }
}
