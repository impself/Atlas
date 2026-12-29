import { Link } from "react-router-dom";
import type { SourceReference } from "@/bindings";

export function SourceReferenceList({ references }: { references: SourceReference[] }) {
  if (references.length === 0) return null;

  return (
    <div className="space-y-1.5 border-t pt-3">
      <h4 className="text-xs font-medium text-muted-foreground">原文依据</h4>
      {references.map((reference, index) => (
        <Link
          key={`${reference.articleId}-${reference.blockId}-${index}`}
          to={`/reading/${reference.articleId}`}
          state={{ reference }}
          className="block w-full rounded border bg-muted/25 p-2 text-left text-xs hover:border-ring"
        >
          <blockquote className="border-l-2 border-primary/50 pl-2">{reference.quote}</blockquote>
          <p className="mt-1 text-muted-foreground">{reference.note}</p>
        </Link>
      ))}
    </div>
  );
}
