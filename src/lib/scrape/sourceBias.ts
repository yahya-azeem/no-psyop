export type Leaning = 'left' | 'center' | 'right' | 'unknown';

const biasMap: Record<string, Leaning> = {
  // ——— Substack ———
  'zeteo': 'left',
  'palestinewillbefree': 'left',
  'thecontrapuntal': 'left',
  'muhammad': 'left',
  'continuinged': 'left',
  'deeplearningfocus': 'left',
  'deepmanifold': 'left',
  'todataandbeyond': 'left',
  '3blue1brown': 'center',
  'ainewsletter': 'center',
  'andrewwlu': 'center',
  'bojan': 'center',
  'brian': 'center',
  // ——— RSS domains ———
  'hnrss.org': 'center',
  'aljazeera.com': 'center',
  'reuters.com': 'center',
  'ap.org': 'center',
  'npr.org': 'center',
  'bbc.com': 'center',
  'bbc.co.uk': 'center',
  'theguardian.com': 'left',
  'nytimes.com': 'center',
  'wsj.com': 'right',
  'foxnews.com': 'right',
  'breitbart.com': 'right',
  'dailymail.co.uk': 'right',
  'washingtontimes.com': 'right',
  'washingtonexaminer.com': 'right',
  'nationalreview.com': 'right',
  'reason.com': 'right',
  'cnn.com': 'center',
  'msnbc.com': 'left',
  'huffpost.com': 'left',
  'vox.com': 'left',
  'motherjones.com': 'left',
  'thenation.com': 'left',
  'newyorker.com': 'center',
  'economist.com': 'center',
  'bloomberg.com': 'center',
  'forbes.com': 'center',
  'politico.com': 'center',
  'thehill.com': 'center',
  'newsmax.com': 'right',
  'zerohedge.com': 'right',
  'infowars.com': 'right',
};

export function classifySource(authorId: string): Leaning {
  if (!authorId) return 'unknown';
  const key = authorId
    .replace(/^(li:|substack:|https?:\/\/)/, '')
    .replace(/\.substack\.com.*$/, '')
    .replace(/\.(com|org|co\.uk)\/.*$/, '')
    .replace(/^www\./, '')
    .toLowerCase();
  return biasMap[key] ?? 'unknown';
}

export function leaningLabel(leaning: Leaning): string {
  switch (leaning) {
    case 'left': return 'Left';
    case 'center': return 'Center';
    case 'right': return 'Right';
    default: return 'Unknown';
  }
}