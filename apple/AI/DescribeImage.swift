import Foundation
import FoundationModels
import ImageIO

/// How the words of a suggested file name are written.
enum NameStyle: String, Decodable {
    case sentence, title, kebab, snake
}

struct ImageReply: Encodable {
    /// File name without an extension.
    let name: String
    let description: String
}

@Generable
private struct ImageSummary {
    @Guide(description: "Two to six plain words that name the main subject. No punctuation, date or file extension.")
    var name: String
    @Guide(description: "One plain sentence that says what the image shows.")
    var description: String
}

func describeImage(at path: String, style: NameStyle, date: String?) async throws -> ImageReply {
    let model = SystemLanguageModel.default
    if let reason = model.unavailableReason { throw Failure(reason) }
    guard model.capabilities.contains(.vision) else {
        throw Failure("The Apple Intelligence model on this Mac cannot read images.")
    }
    let image = try loadImage(at: path)
    let session = LanguageModelSession(
        model: model,
        instructions: """
            You name image files. Look at the image and say what it shows. For a screenshot, name the app or page \
            and its topic. When text in the image identifies it, use that text.
            """)
    let summary = try await session.respond(generating: ImageSummary.self) {
        "Name and describe this image."
        Attachment(image)
    }.content

    let name = fileName(summary.name, style: style, date: date)
    guard !name.isEmpty else { throw Failure("The model did not suggest a name for this image.") }
    return ImageReply(name: name, description: summary.description)
}

private func loadImage(at path: String) throws -> CGImage {
    let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: 1536,
    ]
    guard let source = CGImageSourceCreateWithURL(URL(filePath: path) as CFURL, nil),
        let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    else { throw Failure("Could not open an image at \(path).") }
    return image
}

func fileName(_ suggestion: String, style: NameStyle, date: String?) -> String {
    let words = suggestion.split { !$0.isLetter && !$0.isNumber && $0 != "'" && $0 != "’" }.prefix(10).map(String.init)
    let styled: [String]
    let separator: String
    switch style {
    case .sentence: (styled, separator) = (words, " ")
    case .title: (styled, separator) = (words.map { $0.prefix(1).uppercased() + $0.dropFirst() }, " ")
    case .kebab: (styled, separator) = (words.map { $0.lowercased() }, "-")
    case .snake: (styled, separator) = (words.map { $0.lowercased() }, "_")
    }
    guard !styled.isEmpty else { return "" }
    let safeDate = date?.replacing("/", with: "-").replacing(":", with: ".")
    return ([safeDate].compactMap { $0 }.filter { !$0.isEmpty } + styled).joined(separator: separator)
}
