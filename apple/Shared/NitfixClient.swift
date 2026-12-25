import Darwin
import Foundation

/// Any JSON value. Menu arguments pass through the clients unread.
enum JSONValue: Codable, Hashable, Sendable {
    case null
    case bool(Bool)
    case integer(Int64)
    case number(Double)
    case string(String)
    case array([JSONValue])
    case object([String: JSONValue])

    init(from decoder: any Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() {
            self = .null
        } else if let value = try? container.decode(Bool.self) {
            self = .bool(value)
        } else if let value = try? container.decode(Int64.self) {
            self = .integer(value)
        } else if let value = try? container.decode(Double.self) {
            self = .number(value)
        } else if let value = try? container.decode(String.self) {
            self = .string(value)
        } else if let value = try? container.decode([JSONValue].self) {
            self = .array(value)
        } else {
            self = .object(try container.decode([String: JSONValue].self))
        }
    }

    func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .null: try container.encodeNil()
        case .bool(let value): try container.encode(value)
        case .integer(let value): try container.encode(value)
        case .number(let value): try container.encode(value)
        case .string(let value): try container.encode(value)
        case .array(let value): try container.encode(value)
        case .object(let value): try container.encode(value)
        }
    }
}

struct Invocation: Encodable, Sendable {
    var paths: [String] = []
    var container: String?
    var text: String?
    var args: JSONValue = .null
}

struct Request: Encodable, Sendable {
    let op: String
    var id: String?
    var arg: JSONValue?
    var invocation: Invocation?
    var on: Bool?
    var options: JSONValue?

    static let list = Request(op: "list")

    static func enable(_ id: String, _ on: Bool) -> Request {
        Request(op: "enable", id: id, on: on)
    }

    static func setOptions(_ id: String, _ options: JSONValue) -> Request {
        Request(op: "set-options", id: id, options: options)
    }

    static func run(_ id: String, _ invocation: Invocation) -> Request {
        Request(op: "run", id: id, invocation: invocation)
    }

    static func finderMenu(_ invocation: Invocation) -> Request {
        Request(op: "finder-menu", invocation: invocation)
    }

    static func finderPick(_ id: String, arg: JSONValue, _ invocation: Invocation) -> Request {
        Request(op: "finder-pick", id: id, arg: arg, invocation: invocation)
    }
}

struct MenuEntry: Decodable, Sendable {
    let id: String
    let title: String
    let arg: JSONValue
    let symbol: String?
    let children: [MenuEntry]

    private enum Key: CodingKey { case id, title, arg, symbol, children }

    init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Key.self)
        id = try container.decode(String.self, forKey: .id)
        title = try container.decode(String.self, forKey: .title)
        arg = try container.decodeIfPresent(JSONValue.self, forKey: .arg) ?? .null
        symbol = try container.decodeIfPresent(String.self, forKey: .symbol)
        children = try container.decodeIfPresent([MenuEntry].self, forKey: .children) ?? []
    }
}

struct Output: Decodable, Sendable {
    let text: String?
    let paths: [String]?
}

struct FeatureState: Decodable, Sendable {
    let id: String
    let enabled: Bool
    let options: JSONValue?
    let problem: String?
}

struct Response: Decodable, Sendable {
    let status: String
    let features: [FeatureState]?
    let entries: [MenuEntry]?
    let output: Output?
    let message: String?
}

enum NitfixError: LocalizedError {
    case notRunning
    case timedOut
    case connection(Int32)
    case failed(String)

    var errorDescription: String? {
        switch self {
        case .notRunning: "Nitfix is not running. Open it and try again."
        case .timedOut: "Nitfix took too long to answer."
        case .connection(let code): "Could not talk to Nitfix: \(String(cString: strerror(code)))."
        case .failed(let message): message
        }
    }
}

/// Blocking client for the Nitfix socket: one JSON line out, one back, then close.
enum NitfixClient {
    static let menuTimeout: Duration = .milliseconds(300)
    static let runTimeout: Duration = .seconds(30)

    /// `timeout` covers the whole exchange, not each step.
    static func send(_ request: Request, timeout: Duration) throws -> Response {
        let deadline = ContinuousClock.now + timeout
        var line = try JSONEncoder().encode(request)
        line.append(0x0A)

        let descriptor = try connect(until: deadline)
        defer { close(descriptor) }
        try write(line, to: descriptor, until: deadline)
        let response = try JSONDecoder().decode(Response.self, from: readLine(from: descriptor, until: deadline))
        if response.status == "error" {
            throw NitfixError.failed(response.message ?? "Nitfix could not finish the action.")
        }
        return response
    }

    /// The sandbox points `NSHomeDirectory` at the container, so ask the user database.
    private static func socketPath() throws -> String {
        guard let user = getpwuid(getuid()) else { throw NitfixError.connection(errno) }
        return String(cString: user.pointee.pw_dir) + "/Library/Application Support/Nitfix/nitfix.sock"
    }

    private static func connect(until deadline: ContinuousClock.Instant) throws -> Int32 {
        let path = try socketPath()
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        guard path.utf8.count < MemoryLayout.size(ofValue: address.sun_path) else {
            throw NitfixError.connection(ENAMETOOLONG)
        }
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: path.utf8) }

        let descriptor = socket(AF_UNIX, SOCK_STREAM, 0)
        guard descriptor >= 0 else { throw NitfixError.connection(errno) }
        do {
            var on: Int32 = 1
            let size = socklen_t(MemoryLayout<Int32>.size)
            guard setsockopt(descriptor, SOL_SOCKET, SO_NOSIGPIPE, &on, size) == 0,
                fcntl(descriptor, F_SETFL, O_NONBLOCK) == 0
            else { throw NitfixError.connection(errno) }

            let result = withUnsafePointer(to: &address) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    Darwin.connect(descriptor, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
                }
            }
            if result != 0 {
                var code = errno
                if code == EINPROGRESS {
                    try wait(for: POLLOUT, on: descriptor, until: deadline)
                    var length = size
                    guard getsockopt(descriptor, SOL_SOCKET, SO_ERROR, &code, &length) == 0 else {
                        throw NitfixError.connection(errno)
                    }
                }
                if code == ENOENT || code == ECONNREFUSED { throw NitfixError.notRunning }
                if code != 0 { throw NitfixError.connection(code) }
            }
            return descriptor
        } catch {
            close(descriptor)
            throw error
        }
    }

    private static func write(_ data: Data, to descriptor: Int32, until deadline: ContinuousClock.Instant) throws {
        try data.withUnsafeBytes { bytes in
            var sent = 0
            while sent < bytes.count {
                let count = Darwin.write(descriptor, bytes.baseAddress! + sent, bytes.count - sent)
                if count >= 0 {
                    sent += count
                } else if errno == EAGAIN {
                    try wait(for: POLLOUT, on: descriptor, until: deadline)
                } else if errno != EINTR {
                    throw NitfixError.connection(errno)
                }
            }
        }
    }

    private static func readLine(from descriptor: Int32, until deadline: ContinuousClock.Instant) throws -> Data {
        var line = Data()
        var chunk = [UInt8](repeating: 0, count: 16_384)
        while true {
            let count = read(descriptor, &chunk, chunk.count)
            if count > 0 {
                if let end = chunk[..<count].firstIndex(of: 0x0A) {
                    line.append(contentsOf: chunk[..<end])
                    return line
                }
                line.append(contentsOf: chunk[..<count])
            } else if count == 0 {
                if line.isEmpty { throw NitfixError.connection(ECONNRESET) }
                return line
            } else if errno == EAGAIN {
                try wait(for: POLLIN, on: descriptor, until: deadline)
            } else if errno != EINTR {
                throw NitfixError.connection(errno)
            }
        }
    }

    private static func wait(for events: Int32, on descriptor: Int32, until deadline: ContinuousClock.Instant) throws {
        while true {
            let left = ContinuousClock.now.duration(to: deadline)
            guard left > .zero else { throw NitfixError.timedOut }
            var poller = pollfd(fd: descriptor, events: Int16(events), revents: 0)
            let ready = poll(&poller, 1, Int32((left / .milliseconds(1)).rounded(.up)))
            if ready > 0 { return }
            if ready < 0 && errno != EINTR { throw NitfixError.connection(errno) }
        }
    }
}
