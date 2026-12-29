import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { ArrowUpRight, ChevronDown, ChevronRight, Link2 } from "lucide-react";
import { useNoteBacklinks } from "./api";
import { LinkedNotesPanel } from "./linked-notes-panel";

interface NoteBacklinksPanelProps {
  noteId: string;
}

/**
 * 知识笔记底部的可折叠「双向引用」面板（C3.4）：
 * - 主动管理本笔记引用的其他笔记；
 * - 反向展示引用了本笔记的项目、决策、面试题、来源踩坑及其他笔记，按稳定 ID 直达原文。
 */
export function NoteBacklinksPanel({ noteId }: NoteBacklinksPanelProps) {
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const backlinks = useNoteBacklinks(noteId);

  const data = backlinks.data;
  const totalCount = data
    ? data.projects.length +
      data.decisions.length +
      data.interview_questions.length +
      data.interview_rounds.length +
      data.source_pitfalls.length +
      data.referenced_by_notes.length +
      data.references_notes.length
    : 0;

  return (
    <div className="border-t bg-muted/15 px-4 py-2">
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        className="flex w-full items-center gap-1.5 text-xs font-medium text-muted-foreground hover:text-foreground"
      >
        {open ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
        <Link2 className="size-3.5" />
        关联与反向引用（{totalCount}）
      </button>

      {open && (
        <div className="mt-2.5 grid max-h-72 grid-cols-1 gap-3 overflow-y-auto pb-1 lg:grid-cols-2">
          <LinkedNotesPanel
            sourceType="note"
            sourceId={noteId}
            returnPath={`/kb?note=${noteId}`}
            title="本笔记引用的其他笔记"
          />

          <section className="flex flex-col gap-2 rounded-lg border bg-card p-3.5 text-xs">
            <h3 className="font-semibold">反向引用与来源</h3>
            {data &&
            data.projects.length === 0 &&
            data.decisions.length === 0 &&
            data.interview_questions.length === 0 &&
            data.interview_rounds.length === 0 &&
            data.source_pitfalls.length === 0 &&
            data.referenced_by_notes.length === 0 ? (
              <p className="text-muted-foreground">暂无其他项目、决策、面试题或笔记引用本文。</p>
            ) : (
              <div className="flex flex-col gap-2">
                {data && data.interview_rounds.length > 0 && (
                  <BacklinkGroup
                    heading="关联面试轮次"
                    items={data.interview_rounds.map((r) => ({
                      row_key: r.round_id,
                      entity_id: r.application_id,
                      title: `${r.company} · ${r.role_title}`,
                      folder_path: r.round_name,
                    }))}
                    onOpen={(item) => navigate(`/career?app=${item.entity_id}`)}
                  />
                )}
                {data && data.source_pitfalls.length > 0 && (
                  <BacklinkGroup
                    heading="来源踩坑（整理前原文）"
                    items={data.source_pitfalls}
                    onOpen={(item) =>
                      navigate(
                        item.project_id
                          ? `/projects/${item.project_id}?tab=pitfalls&drawer=${item.entity_id}`
                          : `/pitfalls?drawer=${item.entity_id}`,
                      )
                    }
                  />
                )}
                {data && data.projects.length > 0 && (
                  <BacklinkGroup
                    heading="引用项目"
                    items={data.projects}
                    onOpen={(item) => navigate(`/projects/${item.entity_id}`)}
                  />
                )}
                {data && data.decisions.length > 0 && (
                  <BacklinkGroup
                    heading="关联决策（ADR）"
                    items={data.decisions}
                    onOpen={(item) =>
                      item.project_id &&
                      navigate(`/projects/${item.project_id}?tab=decisions&drawer=${item.entity_id}`)
                    }
                  />
                )}
                {data && data.interview_questions.length > 0 && (
                  <BacklinkGroup
                    heading="关联面试题"
                    items={data.interview_questions}
                    onOpen={(item) =>
                      item.project_id &&
                      navigate(`/projects/${item.project_id}?tab=interview&drawer=${item.entity_id}`)
                    }
                  />
                )}
                {data && data.referenced_by_notes.length > 0 && (
                  <BacklinkGroup
                    heading="引用本文的其他笔记"
                    items={data.referenced_by_notes}
                    onOpen={(item) => navigate(`/kb?note=${item.entity_id}`)}
                  />
                )}
              </div>
            )}
          </section>
        </div>
      )}
    </div>
  );
}

function BacklinkGroup({
  heading,
  items,
  onOpen,
}: {
  heading: string;
  items: Array<{
    row_key?: string;
    entity_id: string;
    title: string;
    project_id?: string | null;
    project_name?: string | null;
    folder_path?: string | null;
  }>;
  onOpen: (item: {
    row_key?: string;
    entity_id: string;
    title: string;
    project_id?: string | null;
    project_name?: string | null;
    folder_path?: string | null;
  }) => void;
}) {
  return (
    <div className="flex flex-col gap-1">
      <p className="text-[11px] font-medium text-muted-foreground">{heading}</p>
      <ul className="divide-y rounded-md border bg-background">
        {items.map((item) => (
          <li key={item.row_key ?? item.entity_id}>
            <button
              type="button"
              onClick={() => onOpen(item)}
              className="flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left hover:bg-muted/50"
            >
              <span className="truncate font-medium">{item.title}</span>
              <span className="inline-flex shrink-0 items-center gap-1 text-[10px] text-muted-foreground">
                {item.project_name ?? item.folder_path ?? "打开"}
                <ArrowUpRight className="size-3" />
              </span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
