/**
 * The head every label shares, up to and including its last `-` or `_`, else an empty string.
 *
 * Robots of one site are often serialled after the site (`site_050-lift-006`), so on a crowded map
 * that shared head carries nothing and only widens every label. The map drops it; lists and popups
 * keep the full name. Fewer than two labels share nothing, and every label keeps at least one
 * character of its own.
 */
export function sharedLabelHead(labels: readonly string[]): string {
  if (labels.length < 2) return '';
  let common = labels[0];
  for (const label of labels) {
    let i = 0;
    while (i < common.length && i < label.length && common[i] === label[i]) i += 1;
    common = common.slice(0, i);
    if (!common) return '';
  }
  const cut = Math.max(common.lastIndexOf('-'), common.lastIndexOf('_'));
  if (cut < 0 || labels.some((label) => label.length <= cut + 1)) return '';
  return common.slice(0, cut + 1);
}
