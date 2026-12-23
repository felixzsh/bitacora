// Pure helper functions for the Focustime panel.
// Kept free of QML imports so they can be tested with plain node.

function validColor(value) {
  return typeof value === "string" &&
    /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(value)
}

function duration(seconds, fmt) {
  fmt = fmt || function (v) { return String(v) }
  var s = Math.max(0, Math.round(Number(seconds) || 0))
  if (s <= 0) return "0m"
  if (s < 60) return fmt(s) + "s"
  var h = Math.floor(s / 3600)
  var m = Math.floor((s % 3600) / 60)
  if (h > 0) return m > 0 ? fmt(h) + "h " + fmt(m) + "m" : fmt(h) + "h"
  return fmt(m) + "m"
}

function safeText(value, max) {
  var s = String(value === null || value === undefined ? "" : value)
  s = s.replace(/[\u0000-\u001f\u007f]/g, " ").replace(/[<>]/g, "")
  max = max || 80
  if (s.length > max) s = s.slice(0, Math.max(0, max - 1)) + "…"
  return s
}

function topApps(apps, n) {
  if (!apps || !apps.length) return []
  return apps.slice(0, n)
}

function restAppsSeconds(apps, n) {
  if (!apps || apps.length <= n) return 0
  var total = 0
  for (var i = n; i < apps.length; i++)
    total += Number(apps[i].seconds) || 0
  return total
}

function maxSeconds(list) {
  var max = 0
  if (!list) return 0
  for (var i = 0; i < list.length; i++) {
    var v = Number(list[i].total_seconds !== undefined
      ? list[i].total_seconds : list[i].seconds) || 0
    if (v > max) max = v
  }
  return max
}

function hourLabel(hour) {
  var h = Math.floor(Number(hour) || 0)
  return (h < 10 ? "0" : "") + h + ":00"
}

function hourShort(hour) {
  var h = Math.floor(Number(hour) || 0)
  return (h < 10 ? "0" : "") + h
}

function dayOfMonth(dateStr) {
  var parts = String(dateStr || "").split("-")
  return parts.length === 3 ? Number(parts[2]) : 0
}

function monthLabel(dateStr, locale) {
  var parts = String(dateStr || "").split("-")
  if (parts.length !== 3) return ""
  var d = new Date(Number(parts[0]), Number(parts[1]) - 1, 1)
  if (isNaN(d.getTime())) return ""
  if (locale && typeof d.toLocaleDateString === "function") {
    try {
      if (typeof locale === "string")
        return d.toLocaleDateString(locale, { month: "long", year: "numeric" })
      return d.toLocaleDateString(locale, "MMMM yyyy")
    } catch (e) {}
  }
  return String(parts[0]) + "-" + String(parts[1])
}

function dayShort(dateStr, locale) {
  var parts = String(dateStr || "").split("-")
  if (parts.length !== 3) return ""
  var d = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]))
  if (isNaN(d.getTime())) return ""
  if (locale && typeof locale.dayName === "function") {
    var fmt = (typeof Locale !== "undefined" && Locale.ShortFormat) || 1
    return locale.dayName(d.getDay(), fmt)
  }
  return String(d.getDay())
}

function dateLabel(dateStr, locale, withYear) {
  var parts = String(dateStr || "").split("-")
  if (parts.length !== 3) return ""
  var d = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]))
  if (isNaN(d.getTime())) return ""
  if (locale && typeof d.toLocaleDateString === "function") {
    try {
      if (typeof locale === "string") {
        var opts = { weekday: "short", day: "numeric", month: "short" }
        if (withYear) opts.year = "numeric"
        return d.toLocaleDateString(locale, opts)
      }
      return d.toLocaleDateString(locale,
        withYear ? "ddd, d MMM yyyy" : "ddd, d MMM")
    } catch (e) {}
  }
  return String(dateStr)
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    validColor: validColor,
    duration: duration,
    safeText: safeText,
    topApps: topApps,
    restAppsSeconds: restAppsSeconds,
    maxSeconds: maxSeconds,
    hourLabel: hourLabel,
    hourShort: hourShort,
    dayOfMonth: dayOfMonth,
    monthLabel: monthLabel,
    dayShort: dayShort,
    dateLabel: dateLabel,
  }
}
