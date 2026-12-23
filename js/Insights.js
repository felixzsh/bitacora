// Manual insight-card paging for Focustime: a few cards per page, navigated
// with the panel's prev/next buttons.

function pageCount(pool, size) {
  var list = pool || []
  if (!list.length || size <= 0)
    return 0
  return Math.ceil(list.length / size)
}

function page(pool, index, size) {
  var list = pool || []
  if (!list.length || size <= 0)
    return []
  var pages = pageCount(list, size)
  var current = ((index % pages) + pages) % pages
  var start = current * size
  return list.slice(start, start + size)
}

function shift(index, delta, pages) {
  if (pages <= 1)
    return 0
  return ((index + delta) % pages + pages) % pages
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    pageCount: pageCount,
    page: page,
    shift: shift,
  }
}
