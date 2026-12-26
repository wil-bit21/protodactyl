export interface Searchable {
  id: string;
  title: string;
  keywords?: string[];
}

function wordsOf(text: string): string[] {
  return text.split(/[^a-z0-9]+/).filter((word) => word.length > 0);
}

function scattered(text: string, word: string): boolean {
  let at = 0;
  for (const letter of word) {
    at = text.indexOf(letter, at);
    if (at === -1) return false;
    at += 1;
  }
  return true;
}

function wordScore(title: string, titleWords: string[], keywords: string[], word: string): number {
  const singular = word.length > 3 && word.endsWith("s") ? word.slice(0, -1) : null;
  const own = singleScore(title, titleWords, keywords, word);
  if (!singular) return own;
  const reduced = singleScore(title, titleWords, keywords, singular);
  return Math.max(own, reduced > 0 ? reduced - 25 : 0);
}

function singleScore(title: string, titleWords: string[], keywords: string[], word: string): number {
  let best = 0;
  if (title.startsWith(word)) best = 100;
  else if (titleWords.some((entry) => entry.startsWith(word))) best = 80;
  else if (keywords.includes(word)) best = 70;
  else if (title.includes(word)) best = 50;
  else if (keywords.some((entry) => entry.startsWith(word))) best = 40;
  else if (keywords.some((entry) => entry.includes(word))) best = 25;
  else if (scattered(title, word)) best = 10;
  return best;
}

export function score(item: Searchable, query: string): number {
  const wanted = query.toLowerCase().split(/[\s._-]+/).filter((word) => word.length > 0);
  if (!wanted.length) return 1;
  const title = item.title.toLowerCase();
  const titleWords = wordsOf(title);
  const keywords = (item.keywords ?? []).flatMap((entry) => wordsOf(entry.toLowerCase()));
  let total = 0;
  for (const word of wanted) {
    const value = wordScore(title, titleWords, keywords, word);
    if (value === 0) return 0;
    total += value;
  }
  if (title.startsWith(wanted.join(" "))) total += 50;
  const names = title.split(/\s+/);
  if (query.toLowerCase().split(/\s+/).some((name) => name.includes(".") && names.includes(name))) total += 25;
  return total;
}

export function rank<T extends Searchable>(items: T[], query: string, recent: string[] = []): T[] {
  const place = (id: string) => {
    const at = recent.indexOf(id);
    return at === -1 ? Number.POSITIVE_INFINITY : at;
  };
  const scored = items.map((item, order) => ({ item, order, value: score(item, query), recent: place(item.id) }));
  return scored
    .filter((entry) => entry.value > 0)
    .sort((a, b) => b.value - a.value || a.recent - b.recent || a.order - b.order)
    .map((entry) => entry.item);
}
