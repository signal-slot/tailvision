// SPDX-License-Identifier: MIT
//
// Fill-the-screen firmware for the M5Stack Core Basic (ESP32, ILI9342C
// 320x240, mounted landscape 320 wide x 240 high).
//
// Purpose: light the whole panel so the four corners of the *panel itself*
// can be seen from tailvision-02's camera and hand-measured, and so the
// detector can be scored against a screen that is not dark. See README.md.
//
// Pictures (M5_FILL_PICTURE, or the buttons at run time):
//   0  all white                      <- default, what the truth is measured from
//   1  white with a 1 px red border   <- geometry check: outermost row/column
//   2  black with a 1 px red border
//
// The geometry is left to M5GFX's Panel_ILI9342 on purpose: it knows the
// Core Basic's offsets, its landscape rotation and the ILI9342C inversion
// (M5GFX/src/M5GFX.cpp, Panel_M5Stack), and the drawing calls go through it,
// so drawing on the outermost row and column can only be wrong in a way the
// border shows. The sketch prints what the driver reports over serial at
// boot, so a driver that is off by a pixel says so.

#include <M5Unified.h>

#ifndef M5_FILL_PICTURE
#define M5_FILL_PICTURE 0
#endif

#if M5_FILL_PICTURE < 0 || M5_FILL_PICTURE > 2
#error "M5_FILL_PICTURE must be 0 (white), 1 (white + border) or 2 (black + border)"
#endif

namespace {

constexpr int kW = 320;  // ILI9342C landscape width
constexpr int kH = 240;  // ILI9342C landscape height

uint8_t picture = M5_FILL_PICTURE;

// The outermost row and column of whatever the driver thinks the panel is.
// Using width()/height() rather than kW/kH is the point: if the driver's
// panel is smaller, the border sits on *its* edge and the mismatch is
// reported below instead of being drawn off the end of the screen.
void drawBorder()
{
    auto &lcd = M5.Display;
    const int32_t w = lcd.width();
    const int32_t h = lcd.height();
    lcd.drawFastHLine(0, 0, w, TFT_RED);      // top row
    lcd.drawFastHLine(0, h - 1, w, TFT_RED);  // bottom row
    lcd.drawFastVLine(0, 0, h, TFT_RED);      // left column
    lcd.drawFastVLine(w - 1, 0, h, TFT_RED);  // right column
}

void draw(uint8_t which)
{
    auto &lcd = M5.Display;
    switch (which) {
    case 1:
        lcd.fillScreen(TFT_WHITE);
        drawBorder();
        break;
    case 2:
        lcd.fillScreen(TFT_BLACK);
        drawBorder();
        break;
    default:
        lcd.fillScreen(TFT_WHITE);
        break;
    }
}

const char *name(uint8_t which)
{
    switch (which) {
    case 1: return "white + 1px red border";
    case 2: return "black + 1px red border";
    default: return "all white";
    }
}

void report()
{
    auto &lcd = M5.Display;
    Serial.printf("picture %u: %s\n", picture, name(picture));
    Serial.printf("board %u, panel %dx%d, rotation %u, colour depth %u bit\n", static_cast<unsigned>(M5.getBoard()),
                  lcd.width(), lcd.height(), lcd.getRotation(), lcd.getColorDepth());
    if (lcd.width() != kW || lcd.height() != kH) {
        Serial.printf("WARNING: panel is %dx%d, expected %dx%d - the border is not the panel edge\n", lcd.width(),
                      lcd.height(), kW, kH);
    }
}

}  // namespace

void setup()
{
    auto cfg = M5.config();
    M5.begin(cfg);

    // The Core Basic's backlight has no software control (M5GFX's board data
    // for board_M5Stack wires no backlight pin and no backlight expander); it
    // is on whenever the board is. setBrightness is a no-op there and the
    // right call on the boards that do have one, so it stays.
    M5.Display.setBrightness(255);

    // The Core Basic is landscape, 320 wide x 240 high, and that is what
    // M5GFX's Panel_ILI9342 is configured for (memory 320x240, rotation 0).
    // Ask for whichever of the two rotations is 320 wide instead of naming a
    // number: naming one would break the picture if a library release came up
    // the other way, and this way the panel cannot end up portrait.
    if (M5.Display.width() < M5.Display.height()) {
        M5.Display.setRotation(M5.Display.getRotation() ^ 1);
    }

    draw(picture);
    report();
}

void loop()
{
    M5.update();

    if (M5.BtnA.wasPressed()) {
        picture = static_cast<uint8_t>((picture + 1) % 3);
        draw(picture);
        report();
    } else if (M5.BtnB.wasPressed()) {
        picture = static_cast<uint8_t>((picture + 2) % 3);
        draw(picture);
        report();
    } else if (M5.BtnC.wasPressed()) {
        draw(picture);  // redraw after a glitch or a brown-out
        report();
    }

    delay(10);
}