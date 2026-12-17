import init, { EpubReaderEngine, engine_version } from '../pkg/epub_engine';
import type { BookSummary, ChapterStatePayload } from './types';

function byId<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required DOM element #${id}`);
  }
  return el as T;
}

class ReaderController {
  private engine: EpubReaderEngine | null = null;
  private book: BookSummary | null = null;
  private currentChapter = 0;
  private totalHeight = 0;
  private activeFragment: string | null = null;
  private ignoreNextScrollClear = false;
  private renderScheduled = false;

  private readonly canvas = byId<HTMLCanvasElement>('reader-canvas');
  private readonly viewport = byId<HTMLDivElement>('reader-viewport');
  private readonly scrollSpacer = byId<HTMLDivElement>('scroll-spacer');
  private readonly emptyState = byId<HTMLElement>('empty-state');
  private readonly dropZone = byId<HTMLDivElement>('drop-zone');
  private readonly fileInput = byId<HTMLInputElement>('epub-file-input');
  private readonly loadSampleBtn = byId<HTMLButtonElement>('load-sample-btn');
  private readonly wasmStatus = byId<HTMLParagraphElement>('wasm-status');

  private readonly bookTitleEl = byId<HTMLHeadingElement>('book-title');
  private readonly chapterSubtitleEl = byId<HTMLParagraphElement>('chapter-subtitle');
  private readonly errorBanner = byId<HTMLDivElement>('error-banner');
  private readonly errorMessageEl = byId<HTMLSpanElement>('error-message');
  private readonly errorDismissBtn = byId<HTMLButtonElement>('error-dismiss-btn');
  private readonly warningBanner = byId<HTMLDivElement>('warning-banner');
  private readonly warningMessageEl = byId<HTMLSpanElement>('warning-message');
  private readonly warningDismissBtn = byId<HTMLButtonElement>('warning-dismiss-btn');

  private readonly tocToggleBtn = byId<HTMLButtonElement>('toc-toggle-btn');
  private readonly tocCloseBtn = byId<HTMLButtonElement>('toc-close-btn');
  private readonly tocDrawer = byId<HTMLElement>('toc-drawer');
  private readonly tocAuthorEl = byId<HTMLDivElement>('book-meta-author');
  private readonly tocListEl = byId<HTMLElement>('toc-list');

  private readonly fontDecBtn = byId<HTMLButtonElement>('font-dec-btn');
  private readonly fontIncBtn = byId<HTMLButtonElement>('font-inc-btn');
  private readonly fontSizeLabel = byId<HTMLSpanElement>('font-size-label');
  private readonly themeToggleBtn = byId<HTMLButtonElement>('theme-toggle-btn');

  private readonly prevChapterBtn = byId<HTMLButtonElement>('prev-chapter-btn');
  private readonly nextChapterBtn = byId<HTMLButtonElement>('next-chapter-btn');
  private readonly chapterSelect = byId<HTMLSelectElement>('chapter-select');
  private readonly chapterIndicator = byId<HTMLSpanElement>('chapter-indicator');

  async init(): Promise<void> {
    this.bindEvents();
    try {
      await init();
      this.engine = new EpubReaderEngine(this.canvas);
      this.syncViewportSize();
      this.wasmStatus.textContent = `WASM engine v${engine_version()} ready`;
    } catch (err) {
      this.wasmStatus.textContent = 'Failed to initialize WebAssembly engine.';
      this.showError(this.formatError(err));
    }
  }

  private bindEvents(): void {
    this.fileInput.addEventListener('change', () => {
      const file = this.fileInput.files?.[0];
      if (file) {
        void this.loadFile(file);
        this.fileInput.value = '';
      }
    });

    this.loadSampleBtn.addEventListener('click', () => {
      void this.loadSampleBook();
    });

    this.dropZone.addEventListener('dragover', (e) => {
      e.preventDefault();
      this.dropZone.classList.add('drag-over');
    });

    this.dropZone.addEventListener('dragleave', () => {
      this.dropZone.classList.remove('drag-over');
    });

    this.dropZone.addEventListener('drop', (e) => {
      e.preventDefault();
      this.dropZone.classList.remove('drag-over');
      const file = e.dataTransfer?.files?.[0];
      if (file) {
        void this.loadFile(file);
      }
    });

    const readerMain = byId<HTMLElement>('reader-main');
    readerMain.addEventListener('dragover', (e) => {
      e.preventDefault();
    });
    readerMain.addEventListener('drop', (e) => {
      e.preventDefault();
      this.dropZone.classList.remove('drag-over');
      const file = e.dataTransfer?.files?.[0];
      if (file) {
        void this.loadFile(file);
      }
    });

    this.viewport.addEventListener(
      'scroll',
      () => {
        if (this.ignoreNextScrollClear) {
          this.ignoreNextScrollClear = false;
        } else {
          this.activeFragment = null;
        }
        this.scheduleRender();
      },
      { passive: true },
    );

    const resizeObserver = new ResizeObserver(() => {
      this.syncViewportSize();
    });
    resizeObserver.observe(this.viewport);
    window.addEventListener('resize', () => this.syncViewportSize());

    this.prevChapterBtn.addEventListener('click', () => {
      if (this.currentChapter > 0) {
        this.openChapter(this.currentChapter - 1);
      }
    });

    this.nextChapterBtn.addEventListener('click', () => {
      if (this.book && this.currentChapter + 1 < this.book.chapter_count) {
        this.openChapter(this.currentChapter + 1);
      }
    });

    this.chapterSelect.addEventListener('change', () => {
      const idx = Number.parseInt(this.chapterSelect.value, 10);
      if (!Number.isNaN(idx)) {
        this.openChapter(idx);
      }
    });

    this.fontDecBtn.addEventListener('click', () => this.adjustFontSize(-2));
    this.fontIncBtn.addEventListener('click', () => this.adjustFontSize(2));
    this.themeToggleBtn.addEventListener('click', () => this.toggleTheme());

    this.tocToggleBtn.addEventListener('click', () => this.toggleToc());
    this.tocCloseBtn.addEventListener('click', () => this.setTocOpen(false));

    this.errorDismissBtn.addEventListener('click', () => {
      this.errorBanner.hidden = true;
    });
    this.warningDismissBtn.addEventListener('click', () => {
      this.warningBanner.hidden = true;
    });

    window.addEventListener('keydown', (e) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'SELECT')) {
        return;
      }
      if (e.key === 'Escape' && !this.tocDrawer.hidden) {
        this.setTocOpen(false);
      } else if (e.key === 'ArrowLeft' && !this.prevChapterBtn.disabled) {
        this.openChapter(this.currentChapter - 1);
      } else if (e.key === 'ArrowRight' && !this.nextChapterBtn.disabled) {
        this.openChapter(this.currentChapter + 1);
      }
    });
  }

  private async loadFile(file: File): Promise<void> {
    if (!this.engine) {
      this.showError('WASM engine is not initialized yet.');
      return;
    }
    this.clearAlerts();

    try {
      const buffer = await file.arrayBuffer();
      const bytes = new Uint8Array(buffer);
      this.loadEpubBytes(bytes);
    } catch (err) {
      this.showError(`Could not read uploaded file: ${this.formatError(err)}`);
    }
  }

  private async loadSampleBook(): Promise<void> {
    if (!this.engine) {
      this.showError('WASM engine is not initialized yet.');
      return;
    }
    this.clearAlerts();

    try {
      const response = await fetch('/sample-book.epub');
      if (!response.ok) {
        throw new Error(`HTTP ${response.status} while fetching sample EPUB`);
      }
      const bytes = new Uint8Array(await response.arrayBuffer());
      this.loadEpubBytes(bytes);
    } catch (err) {
      this.showError(`Could not load sample EPUB: ${this.formatError(err)}`);
    }
  }

  private loadEpubBytes(bytes: Uint8Array): void {
    if (!this.engine) return;
    try {
      const summaryJson = this.engine.load_epub(bytes);
      const summary = JSON.parse(summaryJson) as BookSummary;
      this.book = summary;

      this.emptyState.hidden = true;
      this.viewport.hidden = false;

      this.bookTitleEl.textContent = summary.metadata.title;
      const authorText = summary.metadata.authors.join(', ');
      this.bookTitleEl.title = `${summary.metadata.title} — ${authorText}`;
      this.tocAuthorEl.textContent = `By ${authorText}`;

      this.populateChapters(summary);
      this.populateToc(summary);
      this.enableReaderControls(true);
      this.syncViewportSize();
      this.openChapter(0);

      if (summary.warnings.length > 0) {
        this.showWarning(summary.warnings.join(' • '));
      }
    } catch (err) {
      this.showError(this.formatError(err));
    }
  }

  private openChapter(index: number, fragment?: string): void {
    if (!this.engine || !this.book) return;
    try {
      const payloadJson = this.engine.open_chapter_at(index, fragment ?? undefined);
      const state = JSON.parse(payloadJson) as ChapterStatePayload;
      this.currentChapter = state.chapter_index;
      this.activeFragment = fragment ?? null;
      this.chapterSubtitleEl.textContent = state.chapter_title;
      this.updateScrollHeight(state.total_height);
      this.setScrollTopSafe(state.scroll_to_y ?? 0);

      this.updateNavControls(state.chapter_index, state.chapter_count);
      this.highlightActiveToc(state.chapter_index);
      this.scheduleRender();

      if (state.warnings.length > 0) {
        this.showWarning(state.warnings.join(' • '));
      } else {
        this.warningBanner.hidden = true;
      }
    } catch (err) {
      this.showError(this.formatError(err));
    }
  }

  private adjustFontSize(delta: number): void {
    if (!this.engine) return;
    const prevScrollRatio = this.getScrollRatio();
    const nextSize = Math.min(32, Math.max(12, this.engine.get_font_size() + delta));
    try {
      const newHeight = this.engine.set_font_size(nextSize);
      this.fontSizeLabel.textContent = `${Math.round(nextSize)}px`;
      this.updateScrollHeight(newHeight);
      this.restoreScrollPosition(prevScrollRatio);
      this.scheduleRender();
    } catch (err) {
      this.showError(this.formatError(err));
    }
  }

  private toggleTheme(): void {
    if (!this.engine) return;
    const nextDark = !this.engine.is_dark_mode();
    try {
      const newHeight = this.engine.set_theme(nextDark);
      document.documentElement.dataset.theme = nextDark ? 'dark' : 'light';
      this.themeToggleBtn.textContent = nextDark ? 'Light Mode' : 'Dark Mode';
      this.themeToggleBtn.setAttribute('aria-pressed', String(nextDark));
      if (this.book) {
        this.updateScrollHeight(newHeight);
      }
      this.scheduleRender();
    } catch (err) {
      this.showError(this.formatError(err));
    }
  }

  private syncViewportSize(): void {
    if (!this.engine) return;
    const prevScrollRatio = this.getScrollRatio();
    const width = this.viewport.clientWidth || window.innerWidth;
    const height = this.viewport.clientHeight || window.innerHeight - 110;
    const dpr = window.devicePixelRatio || 1;
    try {
      const newHeight = this.engine.set_viewport(width, height, dpr);
      if (this.book) {
        this.updateScrollHeight(newHeight);
        this.restoreScrollPosition(prevScrollRatio);
      }
      this.scheduleRender();
    } catch (err) {
      this.showError(this.formatError(err));
    }
  }

  private getScrollRatio(): number {
    const maxScroll = Math.max(0, this.totalHeight - (this.viewport.clientHeight || 0));
    if (maxScroll <= 0) return 0;
    return this.viewport.scrollTop / maxScroll;
  }

  private restoreScrollPosition(prevRatio: number): void {
    if (this.activeFragment && this.engine) {
      this.setScrollTopSafe(this.engine.get_anchor_y(this.activeFragment));
      return;
    }
    const maxScroll = Math.max(0, this.totalHeight - (this.viewport.clientHeight || 0));
    if (maxScroll > 0 && prevRatio > 0) {
      this.setScrollTopSafe(prevRatio * maxScroll);
    }
  }

  private setScrollTopSafe(y: number): void {
    const targetY = Math.max(0, y);
    if (Math.abs(this.viewport.scrollTop - targetY) > 0.5) {
      this.ignoreNextScrollClear = true;
      this.viewport.scrollTop = targetY;
    }
  }

  private updateScrollHeight(totalHeight: number): void {
    this.totalHeight = totalHeight;
    const vpHeight = this.viewport.clientHeight || 0;
    const spacerHeight = Math.max(0, Math.ceil(this.totalHeight - vpHeight));
    this.scrollSpacer.style.height = `${spacerHeight}px`;
  }

  private scheduleRender(): void {
    if (this.renderScheduled || !this.engine) return;
    this.renderScheduled = true;
    requestAnimationFrame(() => {
      this.renderScheduled = false;
      if (!this.engine) return;
      try {
        this.engine.render(this.viewport.scrollTop);
      } catch (err) {
        this.showError(this.formatError(err));
      }
    });
  }

  private populateChapters(book: BookSummary): void {
    this.chapterSelect.innerHTML = '';
    for (const ch of book.chapters) {
      const opt = document.createElement('option');
      opt.value = String(ch.index);
      opt.textContent = `${ch.index + 1}. ${ch.title}`;
      this.chapterSelect.appendChild(opt);
    }
  }

  private populateToc(book: BookSummary): void {
    this.tocListEl.innerHTML = '';
    for (const entry of book.toc) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'toc-item';
      btn.style.paddingLeft = `${0.65 + entry.depth * 0.9}rem`;
      btn.textContent = entry.title;
      if (entry.spine_index === null) {
        btn.disabled = true;
      } else {
        const targetIndex = entry.spine_index;
        const targetFragment = entry.fragment ?? undefined;
        btn.dataset.spineIndex = String(targetIndex);
        btn.addEventListener('click', () => {
          this.openChapter(targetIndex, targetFragment);
          if (window.innerWidth <= 680) {
            this.setTocOpen(false);
          }
        });
      }
      this.tocListEl.appendChild(btn);
    }
  }

  private highlightActiveToc(chapterIndex: number): void {
    const items = this.tocListEl.querySelectorAll<HTMLButtonElement>('.toc-item');
    items.forEach((item) => {
      const idx = item.dataset.spineIndex ? Number.parseInt(item.dataset.spineIndex, 10) : -1;
      item.classList.toggle('active', idx === chapterIndex);
    });
  }

  private updateNavControls(index: number, count: number): void {
    this.prevChapterBtn.disabled = index <= 0;
    this.nextChapterBtn.disabled = index + 1 >= count;
    this.chapterSelect.value = String(index);
    this.chapterIndicator.textContent = `Chapter ${index + 1} of ${count}`;
  }

  private enableReaderControls(enabled: boolean): void {
    this.tocToggleBtn.disabled = !enabled;
    this.fontDecBtn.disabled = !enabled;
    this.fontIncBtn.disabled = !enabled;
    this.chapterSelect.disabled = !enabled;
  }

  private toggleToc(): void {
    this.setTocOpen(this.tocDrawer.hidden);
  }

  private setTocOpen(open: boolean): void {
    this.tocDrawer.hidden = !open;
    this.tocToggleBtn.setAttribute('aria-expanded', String(open));
    requestAnimationFrame(() => this.syncViewportSize());
  }

  private showError(message: string): void {
    this.errorMessageEl.textContent = message;
    this.errorBanner.hidden = false;
  }

  private showWarning(message: string): void {
    this.warningMessageEl.textContent = `Note: ${message}`;
    this.warningBanner.hidden = false;
  }

  private clearAlerts(): void {
    this.errorBanner.hidden = true;
    this.warningBanner.hidden = true;
  }

  private formatError(err: unknown): string {
    if (err instanceof Error) {
      return err.message;
    }
    return String(err);
  }
}

const controller = new ReaderController();
void controller.init();
