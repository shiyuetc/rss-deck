export type Article = {
  deck_id: number;
  id: number;
  feed_id: number;
  feed_title: string;
  title: string | null;
  summary: string | null;
  date: string | null;
  url: string | null;
};

export type DeckArticles = {
  articles: Article[];
  feed_icons: Record<number, string>;
};
