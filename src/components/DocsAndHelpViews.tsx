import React, { useMemo, useState } from "react";
import { BookOpen, Printer, Search, X } from "lucide-react";
import {
  KNOWLEDGE_ARTICLES,
  KNOWLEDGE_CATEGORIES,
  type KnowledgeArticle,
} from "../data/knowledge";

export const DocsView: React.FC = () => {
  const [cat, setCat] = useState("Tất cả");
  const [search, setSearch] = useState("");
  const [reading, setReading] = useState<KnowledgeArticle | null>(null);

  const filteredArticles = useMemo(() => {
    const q = search.trim().toLowerCase();
    return KNOWLEDGE_ARTICLES.filter((a) => {
      if (cat !== "Tất cả" && a.category !== cat) return false;
      if (!q) return true;
      return (
        a.title.toLowerCase().includes(q) ||
        a.summary.toLowerCase().includes(q) ||
        a.category.toLowerCase().includes(q) ||
        a.content.toLowerCase().includes(q)
      );
    });
  }, [cat, search]);

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-hidden text-xs">
      {/* Header + Category Filter + Search */}
      <div className="glass-card p-4 space-y-3 shrink-0">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2">
              <BookOpen className="w-4 h-4 text-blue-600" />
              Bài viết Kỹ thuật &amp; Hướng dẫn Sử dụng (Offline)
            </h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Hướng dẫn chi tiết theo đúng hiện trạng CCTV Manager (Tauri v2 · Rust · GPLv3), hoạt động 100% offline.
            </p>
          </div>

          <div className="flex items-center gap-2">
            <span className="px-3 py-1 rounded-full bg-blue-50 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 font-semibold whitespace-nowrap">
              {filteredArticles.length}/{KNOWLEDGE_ARTICLES.length} bài viết
            </span>
            <div className="relative w-64">
              <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Tìm nhanh (H.265, mpv, SADP, ISAPI, PTZ...)"
                className="input-base pl-9"
              />
            </div>
          </div>
        </div>

        <div className="flex flex-wrap gap-1.5 pt-1 border-t border-slate-200/70 dark:border-slate-800">
          {KNOWLEDGE_CATEGORIES.map((c) => (
            <button
              key={c}
              onClick={() => setCat(c)}
              className={cat === c ? "btn-primary py-1" : "btn-secondary py-1"}
            >
              {c}
            </button>
          ))}
        </div>
      </div>

      {/* Unified Articles Grid */}
      <div className="flex-1 overflow-y-auto pr-0.5">
        {filteredArticles.length === 0 ? (
          <div className="glass-card p-8 text-center text-slate-400">
            Không tìm thấy bài viết nào khớp với "{search}".
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4 gap-3">
            {filteredArticles.map((a) => (
              <div
                key={a.id}
                onClick={() => setReading(a)}
                className="glass-card p-4 flex flex-col justify-between gap-3 hover:border-blue-300 dark:hover:border-blue-700 transition cursor-pointer"
              >
                <div className="space-y-2">
                  <div className="flex items-center justify-between text-[11px]">
                    <span className="px-2.5 py-0.5 rounded-full bg-blue-50 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 font-semibold">
                      {a.category}
                    </span>
                    <span className="text-slate-400">{a.published_at}</span>
                  </div>
                  <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100 leading-snug">
                    {a.title}
                  </h3>
                  <p className="text-xs text-slate-500 dark:text-slate-400 leading-relaxed">
                    {a.summary}
                  </p>
                </div>
                <div className="flex items-center justify-between pt-2 border-t border-slate-200/70 dark:border-slate-800">
                  <span className="text-[11px] text-slate-400">{a.read_time}</span>
                  <button
                    onClick={(e) => {
                      e.stopPropagation();
                      setReading(a);
                    }}
                    className="btn-primary py-1.5"
                  >
                    <BookOpen className="w-3.5 h-3.5" />
                    Xem chi tiết
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Article Reader Modal */}
      {reading && (
        <div
          onClick={() => setReading(null)}
          className="fixed inset-0 z-50 bg-slate-950/50 backdrop-blur-sm flex items-center justify-center p-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="glass-card w-full max-w-2xl p-6 space-y-4 max-h-[85vh] overflow-y-auto"
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <span className="px-2.5 py-0.5 rounded-full bg-blue-50 dark:bg-blue-950/60 text-blue-700 dark:text-blue-300 text-[11px] font-semibold">
                  {reading.category}
                </span>
                <h3 className="text-base font-bold text-slate-900 dark:text-white mt-2">
                  {reading.title}
                </h3>
              </div>
              <button
                onClick={() => setReading(null)}
                className="text-slate-400 hover:text-slate-600 dark:hover:text-slate-200"
              >
                <X className="w-5 h-5" />
              </button>
            </div>
            <div className="text-xs text-slate-700 dark:text-slate-200 whitespace-pre-line leading-relaxed">
              {reading.content}
            </div>
            <div className="flex justify-end gap-2 pt-2 border-t border-slate-200/70 dark:border-slate-800">
              <button onClick={() => window.print()} className="btn-secondary">
                <Printer className="w-3.5 h-3.5" />
                In / Lưu PDF
              </button>
              <button onClick={() => setReading(null)} className="btn-primary">
                Đóng
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
