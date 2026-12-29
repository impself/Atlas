import { useEffect, useLayoutEffect, useRef, useState, type ComponentProps } from "react";
import { MarkdownEditor } from "@/components/editor/markdown-editor";

export function VisibleProjectEditor(props: ComponentProps<typeof MarkdownEditor>) {
  const container = useRef<HTMLDivElement>(null);
  const focusOnMount = useRef(false);
  const [mounted, setMounted] = useState(false);

  useEffect(() => {
    if (mounted) return;
    const element = container.current;
    if (!element) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) {
        observer.disconnect();
        setMounted(true);
      }
    }, { root: element.closest("[data-project-editor-scroll]"), rootMargin: "80px 0px" });
    observer.observe(element);
    return () => observer.disconnect();
  }, [mounted]);

  useLayoutEffect(() => {
    if (mounted && focusOnMount.current) {
      container.current?.querySelector<HTMLElement>('[contenteditable="true"]')?.focus();
    }
  }, [mounted]);

  return (
    <div ref={container}>
      {mounted ? <MarkdownEditor {...props} /> : (
        <button
          type="button"
          className="block min-h-[8.1875rem] w-full rounded-lg border bg-card"
          onFocus={() => {
            focusOnMount.current = true;
            setMounted(true);
          }}
          aria-label={props.placeholder}
        />
      )}
    </div>
  );
}
