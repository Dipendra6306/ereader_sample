export interface BookMetadata {
  title: string;
  authors: string[];
  language: string | null;
  identifier: string | null;
}

export interface ChapterSummary {
  index: number;
  title: string;
  href: string;
}

export interface TocEntry {
  title: string;
  href: string;
  resolved_path: string;
  fragment: string | null;
  spine_index: number | null;
  depth: number;
}

export interface BookSummary {
  metadata: BookMetadata;
  chapter_count: number;
  chapters: ChapterSummary[];
  toc: TocEntry[];
  warnings: string[];
}

export interface ChapterStatePayload {
  chapter_index: number;
  chapter_count: number;
  chapter_title: string;
  total_height: number;
  scroll_to_y: number;
  warnings: string[];
}
