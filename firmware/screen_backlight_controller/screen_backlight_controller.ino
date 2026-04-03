#include <Adafruit_NeoPixel.h>
#include <math.h>
#include <string.h>

namespace {
constexpr uint8_t DATA_PIN = 13;
constexpr uint16_t MAX_LEDS = 300;
constexpr uint16_t DEFAULT_LEDS = 30;
constexpr uint32_t SERIAL_BAUD = 115200;
constexpr uint16_t FRAME_MS = 20;
constexpr uint8_t LINE_BUFFER_SIZE = 96;
constexpr char FIRMWARE_ID[] = "SCREEN_BACKLIGHT";
constexpr uint8_t FIRMWARE_VERSION = 2;

enum Mode : uint8_t {
  MODE_STATIC = 0,
  MODE_FADE = 1,
  MODE_FIRE = 2,
  MODE_CHASE = 3,
};

struct DeviceState {
  bool power = false;
  uint8_t brightness = 160;
  uint8_t red = 255;
  uint8_t green = 180;
  uint8_t blue = 96;
  Mode mode = MODE_STATIC;
  uint8_t speed = 128;
  uint16_t ledCount = DEFAULT_LEDS;
};

Adafruit_NeoPixel strip(MAX_LEDS, DATA_PIN, NEO_GRB + NEO_KHZ800);
DeviceState state;
char lineBuffer[LINE_BUFFER_SIZE];
uint8_t lineLength = 0;
uint32_t lastFrameAt = 0;
bool forceRender = true;

uint8_t clampByte(int value, uint8_t minimumValue, uint8_t maximumValue) {
  if (value < minimumValue) {
    return minimumValue;
  }
  if (value > maximumValue) {
    return maximumValue;
  }
  return static_cast<uint8_t>(value);
}

uint16_t clampLedCount(int value) {
  if (value < 1) {
    return 1;
  }
  if (value > MAX_LEDS) {
    return MAX_LEDS;
  }
  return static_cast<uint16_t>(value);
}

uint16_t periodFromSpeed(uint8_t speed) {
  return map(speed, 1, 255, 6000, 350);
}

float phaseFromPeriod(uint16_t periodMs) {
  if (periodMs == 0) {
    return 0.0f;
  }
  return static_cast<float>(millis() % periodMs) / static_cast<float>(periodMs);
}

float pulseWave() {
  const float phase = phaseFromPeriod(periodFromSpeed(state.speed));
  if (phase < 0.12f) {
    return phase / 0.12f;
  }
  const float tail = 1.0f - ((phase - 0.12f) / 0.88f);
  return tail < 0.0f ? 0.0f : tail;
}

float fadeWave() {
  const float phase = phaseFromPeriod(periodFromSpeed(state.speed));
  if (phase < 0.5f) {
    return phase * 2.0f;
  }
  return (1.0f - phase) * 2.0f;
}

float breathWave() {
  const float phase = phaseFromPeriod(periodFromSpeed(state.speed));
  const float wave = 0.5f - (0.5f * cosf(phase * 2.0f * PI));
  return 0.08f + (wave * 0.92f);
}

uint8_t pseudoNoise(uint16_t seed) {
  uint32_t value = seed;
  value ^= value << 7;
  value ^= value >> 9;
  value ^= value << 8;
  return static_cast<uint8_t>(value & 0xFF);
}

uint8_t applyBrightness(uint8_t channel, float intensity) {
  const float brightness = static_cast<float>(state.brightness) / 255.0f;
  float value = static_cast<float>(channel) * brightness * intensity;
  if (value < 0.0f) {
    value = 0.0f;
  }
  if (value > 255.0f) {
    value = 255.0f;
  }
  return static_cast<uint8_t>(value + 0.5f);
}

uint32_t rgbColor(uint8_t red, uint8_t green, uint8_t blue, float intensity) {
  return strip.Color(applyBrightness(red, intensity),
                     applyBrightness(green, intensity),
                     applyBrightness(blue, intensity));
}

uint32_t colorFromHue(uint16_t hue, float intensity) {
  const uint8_t region = (hue / 256) % 6;
  const uint8_t offset = hue % 256;
  const uint8_t rising = offset;
  const uint8_t falling = 255 - offset;

  switch (region) {
    case 0:
      return rgbColor(255, rising, 0, intensity);
    case 1:
      return rgbColor(falling, 255, 0, intensity);
    case 2:
      return rgbColor(0, 255, rising, intensity);
    case 3:
      return rgbColor(0, falling, 255, intensity);
    case 4:
      return rgbColor(rising, 0, 255, intensity);
    default:
      return rgbColor(255, 0, falling, intensity);
  }
}

void reconfigureStrip(uint16_t requestedCount) {
  const uint16_t ledCount = clampLedCount(requestedCount);
  if (ledCount == state.ledCount) {
    return;
  }

  state.ledCount = ledCount;
  forceRender = true;
}

void clearInactivePixels() {
  for (uint16_t index = state.ledCount; index < MAX_LEDS; ++index) {
    strip.setPixelColor(index, 0);
  }
}

void renderOff() {
  strip.clear();
  strip.show();
}

void renderStaticColor(float intensity) {
  const uint32_t color = rgbColor(state.red, state.green, state.blue, intensity);
  for (uint16_t index = 0; index < state.ledCount; ++index) {
    strip.setPixelColor(index, color);
  }
  clearInactivePixels();
  strip.show();
}

void renderRainbow() {
  const uint32_t scroll = (millis() * static_cast<uint32_t>(state.speed + 8)) / 24U;
  const uint16_t baseHue = scroll % 1536U;
  const uint16_t step = state.ledCount > 0 ? 1536U / state.ledCount : 0;

  for (uint16_t index = 0; index < state.ledCount; ++index) {
    const uint16_t hue = (baseHue + (index * step)) % 1536U;
    strip.setPixelColor(index, colorFromHue(hue, 1.0f));
  }
  clearInactivePixels();
  strip.show();
}

void renderFire() {
  const uint32_t tick = millis() / static_cast<uint32_t>(map(state.speed, 1, 255, 80, 18));

  for (uint16_t index = 0; index < state.ledCount; ++index) {
    const uint8_t noise = pseudoNoise(static_cast<uint16_t>(tick + (index * 37U)));
    const float intensity = 0.18f + (static_cast<float>(noise) / 255.0f * 0.82f);
    const bool spark = noise > 236;
    const float sparkBoost = spark ? 0.18f : 0.0f;
    const float finalIntensity = intensity + sparkBoost > 1.0f ? 1.0f : intensity + sparkBoost;
    strip.setPixelColor(index, rgbColor(state.red, state.green, state.blue, finalIntensity));
  }

  clearInactivePixels();
  strip.show();
}

void renderChase() {
  const uint16_t period = map(state.speed, 1, 255, 1700, 140);
  const uint16_t position = state.ledCount > 0
                                ? ((millis() % period) * state.ledCount) / period
                                : 0;

  for (uint16_t index = 0; index < state.ledCount; ++index) {
    int16_t distance = static_cast<int16_t>(position) - static_cast<int16_t>(index);
    if (distance < 0) {
      distance += state.ledCount;
    }

    float intensity = 0.0f;
    if (distance == 0) {
      intensity = 1.0f;
    } else if (distance == 1) {
      intensity = 0.45f;
    } else if (distance == 2) {
      intensity = 0.18f;
    }

    strip.setPixelColor(index, rgbColor(state.red, state.green, state.blue, intensity));
  }

  clearInactivePixels();
  strip.show();
}

void publishState(const __FlashStringHelper* prefix) {
  Serial.print(prefix);
  Serial.print(' ');
  Serial.print(state.power ? 1 : 0);
  Serial.print(' ');
  Serial.print(state.brightness);
  Serial.print(' ');
  Serial.print(state.red);
  Serial.print(' ');
  Serial.print(state.green);
  Serial.print(' ');
  Serial.print(state.blue);
  Serial.print(' ');
  Serial.print(static_cast<uint8_t>(state.mode));
  Serial.print(' ');
  Serial.print(state.speed);
  Serial.print(' ');
  Serial.println(state.ledCount);
}

void publishFirmwareLine(const __FlashStringHelper* prefix) {
  Serial.print(prefix);
  Serial.print(' ');
  Serial.print(FIRMWARE_ID);
  Serial.print(' ');
  Serial.println(FIRMWARE_VERSION);
}

void applyModeFrame() {
  if (!state.power) {
    renderOff();
    return;
  }

  switch (state.mode) {
    case MODE_STATIC:
      renderStaticColor(1.0f);
      break;
    case MODE_FADE:
      renderStaticColor(breathWave());
      break;
    case MODE_FIRE:
      renderFire();
      break;
    case MODE_CHASE:
      renderChase();
      break;
  }
}

bool parseSetCommand(const char* payload) {
  char buffer[LINE_BUFFER_SIZE];
  strncpy(buffer, payload, sizeof(buffer) - 1);
  buffer[sizeof(buffer) - 1] = '\0';

  int values[8];
  uint8_t index = 0;
  char* cursor = strtok(buffer, " ");
  while (cursor != nullptr && index < 8) {
    values[index++] = atoi(cursor);
    cursor = strtok(nullptr, " ");
  }

  if (index != 8 || cursor != nullptr) {
    return false;
  }

  state.power = values[0] != 0;
  state.brightness = clampByte(values[1], 1, 255);
  state.red = clampByte(values[2], 0, 255);
  state.green = clampByte(values[3], 0, 255);
  state.blue = clampByte(values[4], 0, 255);
  state.mode = static_cast<Mode>(clampByte(values[5], MODE_STATIC, MODE_CHASE));
  state.speed = clampByte(values[6], 1, 255);
  reconfigureStrip(clampLedCount(values[7]));
  forceRender = true;
  return true;
}

void handleCommand(char* command) {
  if (strcmp(command, "PING") == 0) {
    Serial.println(F("PONG"));
    return;
  }

  if (strcmp(command, "GET") == 0) {
    publishState(F("STATE"));
    return;
  }

  if (strcmp(command, "INFO") == 0) {
    publishFirmwareLine(F("INFO"));
    return;
  }

  if (strncmp(command, "SET ", 4) == 0) {
    if (parseSetCommand(command + 4)) {
      applyModeFrame();
      Serial.println(F("OK"));
    } else {
      Serial.println(F("ERR"));
    }
    return;
  }

  Serial.println(F("ERR"));
}

void pollSerial() {
  while (Serial.available()) {
    const char current = static_cast<char>(Serial.read());
    if (current == '\r') {
      continue;
    }

    if (current == '\n') {
      lineBuffer[lineLength] = '\0';
      if (lineLength > 0) {
        handleCommand(lineBuffer);
      }
      lineLength = 0;
      continue;
    }

    if (lineLength < (LINE_BUFFER_SIZE - 1)) {
      lineBuffer[lineLength++] = current;
    } else {
      lineLength = 0;
    }
  }
}
}  // namespace

void setup() {
  Serial.begin(SERIAL_BAUD);
  strip.begin();
  reconfigureStrip(DEFAULT_LEDS);
  renderOff();
  delay(50);
  publishFirmwareLine(F("READY"));
}

void loop() {
  pollSerial();

  const uint32_t now = millis();
  if (!forceRender && (now - lastFrameAt) < FRAME_MS) {
    return;
  }

  lastFrameAt = now;
  forceRender = false;
  applyModeFrame();
}
