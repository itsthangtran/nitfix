// Draws a QR code, a line of text and a colored square into argv[0].
ObjC.import('Cocoa'); ObjC.import('CoreImage');
function run([path, payload]) {
  const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
    null, 800, 400, 8, 4, true, false, $.NSCalibratedRGBColorSpace, 0, 0).bitmapImageRepByRetaggingWithColorSpace($.NSColorSpace.sRGBColorSpace);
  $.NSGraphicsContext.setCurrentContext($.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep));
  $.NSColor.whiteColor.set; $.NSRectFill($.NSMakeRect(0, 0, 800, 400));
  $.NSColor.colorWithSRGBRedGreenBlueAlpha(0.2, 0.4, 0.6, 1).set; $.NSRectFill($.NSMakeRect(620, 40, 140, 100));
  const attributes = $.NSDictionary.dictionaryWithObjectForKey($.NSFont.systemFontOfSize(40), $.NSFontAttributeName);
  $('Nitfix reads 4217').drawAtPointWithAttributes($.NSMakePoint(400, 250), attributes);
  const filter = $.CIFilter.filterWithName('CIQRCodeGenerator');
  filter.setValueForKey($(payload).dataUsingEncoding(4), 'inputMessage');
  const code = $.NSCIImageRep.imageRepWithCIImage(filter.outputImage);
  $.NSGraphicsContext.currentContext.imageInterpolation = 1;
  code.drawInRect($.NSMakeRect(60, 80, 240, 240));
  rep.representationUsingTypeProperties(4, $({})).writeToFileAtomically(path, true);
}
