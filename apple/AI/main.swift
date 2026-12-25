import Foundation

/// One JSON request on stdin, one JSON response on stdout.
/// A failure prints `{"error": "..."}` and exits with 1.
enum Request: Decodable {
    case translate(text: String, target: String)
    case describeImage(path: String, style: NameStyle, date: String?)
    case nameText(text: String, style: NameStyle)
    case availability

    private enum Key: CodingKey { case op, text, target, path, style, date }

    init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Key.self)
        let op = try container.decode(String.self, forKey: .op)
        switch op {
        case "translate":
            self = .translate(
                text: try container.decode(String.self, forKey: .text),
                target: try container.decode(String.self, forKey: .target))
        case "describe-image":
            self = .describeImage(
                path: try container.decode(String.self, forKey: .path),
                style: try container.decodeIfPresent(NameStyle.self, forKey: .style) ?? .sentence,
                date: try container.decodeIfPresent(String.self, forKey: .date))
        case "name-text":
            self = .nameText(
                text: try container.decode(String.self, forKey: .text),
                style: try container.decodeIfPresent(NameStyle.self, forKey: .style) ?? .sentence)
        case "availability":
            self = .availability
        default:
            throw Failure("Unknown op \"\(op)\".")
        }
    }
}

struct Failure: LocalizedError, Encodable {
    let error: String
    init(_ error: String) { self.error = error }
    var errorDescription: String? { error }
}

func respond(_ value: some Encodable) throws {
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
    FileHandle.standardOutput.write(try encoder.encode(value) + Data([0x0A]))
}

do {
    let input = try FileHandle.standardInput.readToEnd() ?? Data()
    switch try JSONDecoder().decode(Request.self, from: input) {
    case .translate(let text, let target): try respond(try await translate(text, to: target))
    case .describeImage(let path, let style, let date):
        try respond(try await describeImage(at: path, style: style, date: date))
    case .nameText(let text, let style): try respond(try await nameText(text, style: style))
    case .availability: try respond(await availability())
    }
} catch {
    let message =
        switch error {
        case DecodingError.keyNotFound(let key, _): "The request is missing \"\(key.stringValue)\"."
        case DecodingError.typeMismatch(_, let context), DecodingError.valueNotFound(_, let context),
            DecodingError.dataCorrupted(let context):
            "The request is not valid: \(context.debugDescription)"
        default: error.localizedDescription
        }
    try respond(Failure(message))
    exit(1)
}
