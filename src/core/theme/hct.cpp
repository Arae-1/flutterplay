// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/theme/hct.h"

#include <QtMath>

#include <algorithm>
#include <array>
#include <cmath>

namespace Araeplay::ColorScience
{
namespace
{
using Vec3 = std::array<double, 3>;

constexpr double kPi = 3.14159265358979323846;

double clampTone(double tone)
{
    return std::clamp(tone, 0.0, 100.0);
}

double sanitizeDegrees(double degrees)
{
    degrees = std::fmod(degrees, 360.0);
    return degrees < 0.0 ? degrees + 360.0 : degrees;
}

/// The linear value, 0 up to 100, of an 8 bit sRGB channel.
double linearized(int channel)
{
    const double normalized = channel / 255.0;
    return (normalized <= 0.040449936 ? normalized / 12.92 : std::pow((normalized + 0.055) / 1.055, 2.4)) * 100.0;
}

/// The 8 bit sRGB channel for a linear value, 0 up to 100. A value outside the range is clamped.
int delinearized(double linear)
{
    const double normalized = std::clamp(linear, 0.0, 100.0) / 100.0;
    const double encoded = normalized <= 0.0031308 ? normalized * 12.92 : 1.055 * std::pow(normalized, 1.0 / 2.4) - 0.055;
    return std::clamp(static_cast<int>(std::lround(encoded * 255.0)), 0, 255);
}

/// The luminance Y, 0 up to 100, of a tone.
double yFromTone(double tone)
{
    constexpr double kEpsilon = 216.0 / 24389.0;
    constexpr double kKappa = 24389.0 / 27.0;
    const double fy = (tone + 16.0) / 116.0;
    const double cube = fy * fy * fy;
    return (cube > kEpsilon ? cube : tone / kKappa) * 100.0;
}

double toneFromY(double y)
{
    constexpr double kEpsilon = 216.0 / 24389.0;
    constexpr double kKappa = 24389.0 / 27.0;
    const double normalized = y / 100.0;
    return normalized <= kEpsilon ? kKappa * normalized : 116.0 * std::cbrt(normalized) - 16.0;
}

Vec3 xyzFromLinear(const Vec3 &rgb)
{
    return {0.41233895 * rgb[0] + 0.35762064 * rgb[1] + 0.18051042 * rgb[2],
            0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2],
            0.01932141 * rgb[0] + 0.11916382 * rgb[1] + 0.95034478 * rgb[2]};
}

Vec3 linearFromXyz(const Vec3 &xyz)
{
    return {3.241377479238869 * xyz[0] - 1.537665240285185 * xyz[1] - 0.4988536684626805 * xyz[2],
            -0.9691452513005322 * xyz[0] + 1.875885345106787 * xyz[1] + 0.04156585616912063 * xyz[2],
            0.05562093689691305 * xyz[0] - 0.2039552456474213 * xyz[1] + 1.057179911122034 * xyz[2]};
}

/// The fixed viewing conditions of the CAM16 model: the white point D65, a background of tone 50, an average surround.
struct ViewingConditions {
    double n;
    double aw;
    double nbb;
    double ncb;
    double c;
    double nc;
    double fl;
    double z;
    Vec3 rgbD;

    ViewingConditions()
    {
        const Vec3 whitePoint{95.047, 100.0, 108.883};
        const double adaptingLuminance = 200.0 / kPi * yFromTone(50.0) / 100.0;
        const double surround = 2.0;
        const Vec3 white = camRgbFromXyz(whitePoint);
        const double f = 0.8 + surround / 10.0;
        c = surround >= 0.9 ? 0.59 + (0.69 - 0.59) * ((f - 0.9) * 10.0) : 0.525 + (0.59 - 0.525) * ((f - 0.8) * 10.0);
        const double d = std::clamp(f * (1.0 - (1.0 / 3.6) * std::exp((-adaptingLuminance - 42.0) / 92.0)), 0.0, 1.0);
        nc = f;
        for (int i = 0; i < 3; ++i) {
            rgbD[i] = d * (100.0 / white[i]) + 1.0 - d;
        }
        const double k = 1.0 / (5.0 * adaptingLuminance + 1.0);
        const double k4 = k * k * k * k;
        const double k4F = 1.0 - k4;
        fl = k4 * adaptingLuminance + 0.1 * k4F * k4F * std::cbrt(5.0 * adaptingLuminance);
        n = yFromTone(50.0) / whitePoint[1];
        z = 1.48 + std::sqrt(n);
        nbb = 0.725 / std::pow(n, 0.2);
        ncb = nbb;
        Vec3 adapted;
        for (int i = 0; i < 3; ++i) {
            const double factor = std::pow(fl * rgbD[i] * white[i] / 100.0, 0.42);
            adapted[i] = 400.0 * factor / (factor + 27.13);
        }
        aw = (40.0 * adapted[0] + 20.0 * adapted[1] + adapted[2]) / 20.0 * nbb;
    }

    static Vec3 camRgbFromXyz(const Vec3 &xyz)
    {
        return {0.401288 * xyz[0] + 0.650173 * xyz[1] - 0.051461 * xyz[2],
                -0.250268 * xyz[0] + 1.204414 * xyz[1] + 0.045854 * xyz[2],
                -0.002079 * xyz[0] + 0.048952 * xyz[1] + 0.953127 * xyz[2]};
    }

    static Vec3 xyzFromCamRgb(const Vec3 &rgb)
    {
        return {1.862067855087233 * rgb[0] - 1.011254630531685 * rgb[1] + 0.1491867754444517 * rgb[2],
                0.3875265432361372 * rgb[0] + 0.6214474419314753 * rgb[1] - 0.008973985167612521 * rgb[2],
                -0.01584149884933386 * rgb[0] - 0.03412293802851557 * rgb[1] + 1.04996443687785 * rgb[2]};
    }
};

const ViewingConditions &conditions()
{
    static const ViewingConditions instance;
    return instance;
}

struct Cam {
    double hue;
    double chroma;
};

/// The hue and the chroma of CAM16 for a colour in XYZ.
Cam camFromXyz(const Vec3 &xyz)
{
    const ViewingConditions &vc = conditions();
    const Vec3 cone = ViewingConditions::camRgbFromXyz(xyz);
    Vec3 response;
    for (int i = 0; i < 3; ++i) {
        const double adapted = vc.rgbD[i] * cone[i];
        const double factor = std::pow(vc.fl * std::abs(adapted) / 100.0, 0.42);
        response[i] = (adapted < 0.0 ? -1.0 : 1.0) * 400.0 * factor / (factor + 27.13);
    }
    const double a = (11.0 * response[0] - 12.0 * response[1] + response[2]) / 11.0;
    const double b = (response[0] + response[1] - 2.0 * response[2]) / 9.0;
    const double u = (20.0 * response[0] + 20.0 * response[1] + 21.0 * response[2]) / 20.0;
    const double p2 = (40.0 * response[0] + 20.0 * response[1] + response[2]) / 20.0;
    const double hue = sanitizeDegrees(std::atan2(b, a) * 180.0 / kPi);
    const double ac = p2 * vc.nbb;
    const double j = 100.0 * std::pow(std::max(ac / vc.aw, 0.0), vc.c * vc.z);
    const double huePrime = hue < 20.14 ? hue + 360.0 : hue;
    const double eHue = 0.25 * (std::cos(huePrime * kPi / 180.0 + 2.0) + 3.8);
    const double p1 = 50000.0 / 13.0 * eHue * vc.nc * vc.ncb;
    const double t = p1 * std::hypot(a, b) / (u + 0.305);
    const double alpha = std::pow(t, 0.9) * std::pow(1.64 - std::pow(0.29, vc.n), 0.73);
    return {hue, alpha * std::sqrt(j / 100.0)};
}

/// The XYZ colour for a lightness J, a chroma, and a hue of CAM16.
Vec3 xyzFromCam(double j, double chroma, double hue)
{
    const ViewingConditions &vc = conditions();
    const double alpha = (chroma == 0.0 || j == 0.0) ? 0.0 : chroma / std::sqrt(j / 100.0);
    const double t = std::pow(alpha / std::pow(1.64 - std::pow(0.29, vc.n), 0.73), 1.0 / 0.9);
    const double hueRadians = hue * kPi / 180.0;
    const double eHue = 0.25 * (std::cos(hueRadians + 2.0) + 3.8);
    const double ac = vc.aw * std::pow(j / 100.0, 1.0 / (vc.c * vc.z));
    const double p1 = eHue * (50000.0 / 13.0) * vc.nc * vc.ncb;
    const double p2 = ac / vc.nbb;
    const double hueSin = std::sin(hueRadians);
    const double hueCos = std::cos(hueRadians);
    const double gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * hueCos + 108.0 * t * hueSin);
    const double a = gamma * hueCos;
    const double b = gamma * hueSin;
    const Vec3 response{(460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0,
                        (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0,
                        (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0};
    Vec3 cone;
    for (int i = 0; i < 3; ++i) {
        const double magnitude = std::abs(response[i]);
        const double base = std::max(0.0, 27.13 * magnitude / (400.0 - magnitude));
        const double adapted = (response[i] < 0.0 ? -1.0 : 1.0) * (100.0 / vc.fl) * std::pow(base, 1.0 / 0.42);
        cone[i] = adapted / vc.rgbD[i];
    }
    return ViewingConditions::xyzFromCamRgb(cone);
}

/// Solves for the colour at one chroma. It finds the lightness J whose luminance is the wanted one. It gives false when the
/// colour is outside of the sRGB gamut, or when the numbers are not finite.
bool solveAtChroma(double chroma, double hue, double targetY, Vec3 &linear)
{
    double low = 0.0;
    double high = 100.0;
    for (int step = 0; step < 32; ++step) {
        const double middle = (low + high) / 2.0;
        const Vec3 xyz = xyzFromCam(middle, chroma, hue);
        if (!std::isfinite(xyz[1])) {
            return false;
        }
        if (xyz[1] < targetY) {
            low = middle;
        } else {
            high = middle;
        }
    }
    linear = linearFromXyz(xyzFromCam((low + high) / 2.0, chroma, hue));
    constexpr double kTolerance = 0.5;
    return std::all_of(linear.begin(), linear.end(), [](double value) {
        return std::isfinite(value) && value >= -kTolerance && value <= 100.0 + kTolerance;
    });
}

QRgb rgbFromLinear(const Vec3 &linear)
{
    return qRgb(delinearized(linear[0]), delinearized(linear[1]), delinearized(linear[2]));
}
} // namespace

Hct hctFromRgb(QRgb rgb)
{
    const Vec3 linear{linearized(qRed(rgb)), linearized(qGreen(rgb)), linearized(qBlue(rgb))};
    const Vec3 xyz = xyzFromLinear(linear);
    const Cam cam = camFromXyz(xyz);
    return {cam.hue, cam.chroma, toneFromY(xyz[1])};
}

QRgb rgbFromHct(double hue, double chroma, double tone)
{
    tone = clampTone(tone);
    chroma = std::max(chroma, 0.0);
    if (chroma < 0.0001 || tone < 0.0001 || tone > 99.9999) {
        const int grey = delinearized(yFromTone(tone));
        return qRgb(grey, grey, grey);
    }
    hue = sanitizeDegrees(hue);
    const double targetY = yFromTone(tone);
    Vec3 linear;
    if (solveAtChroma(chroma, hue, targetY, linear)) {
        return rgbFromLinear(linear);
    }
    // The gamut has no colour with this chroma. Search the largest chroma that fits.
    double low = 0.0;
    double high = chroma;
    for (int step = 0; step < 20; ++step) {
        const double middle = (low + high) / 2.0;
        Vec3 candidate;
        if (solveAtChroma(middle, hue, targetY, candidate)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    solveAtChroma(low, hue, targetY, linear);
    return rgbFromLinear(linear);
}

double toneOf(QRgb rgb)
{
    return toneFromY(relativeLuminance(rgb) * 100.0);
}

double relativeLuminance(QRgb rgb)
{
    return xyzFromLinear({linearized(qRed(rgb)), linearized(qGreen(rgb)), linearized(qBlue(rgb))})[1] / 100.0;
}

double contrastRatio(QRgb first, QRgb second)
{
    const double a = relativeLuminance(first);
    const double b = relativeLuminance(second);
    return (std::max(a, b) + 0.05) / (std::min(a, b) + 0.05);
}

QRgb withContrast(QRgb colour, QRgb background, double minimumRatio)
{
    if (contrastRatio(colour, background) >= minimumRatio) {
        return colour;
    }
    const Hct hct = hctFromRgb(colour);
    // A dark background needs a lighter colour. A light background needs a darker colour.
    const bool lighter = toneOf(background) < 50.0;
    constexpr double step = 1.0;
    QRgb best = colour;
    for (double tone = hct.tone; tone >= 0.0 && tone <= 100.0; tone += lighter ? step : -step) {
        best = rgbFromHct(hct.hue, hct.chroma, tone);
        if (contrastRatio(best, background) >= minimumRatio) {
            return best;
        }
    }
    return best;
}
} // namespace Araeplay::ColorScience
