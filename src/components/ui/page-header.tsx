import * as React from "react"

import { cn } from "@/lib/utils"

// DESIGN.md Layout → 页面标题区（PageHeader）.
// Bold page title (fixed rem, `font-display`) on the left; small muted meta
// text and page-level actions on the right. Sits directly on the canvas — no
// panel. The single `<h1>` of the page lives here.
// Responsive: a container query on the header itself; below 900px of header
// width (the "compact" window band once the sidebar is subtracted) the meta
// and actions wrap under the title. At or above 900px the title keeps its
// width (capped at two thirds of the row, wrapping beyond that so a long
// collection / platform name cannot overflow the header) and the aside takes
// the remaining space and wraps internally, so a long meta line or the 1.125
// font scale cannot push actions off-screen or collapse the title under the
// meta. The actions group is capped at the aside width (`max-w-full`), so a
// long action row moves to its own line and then wraps button by button
// instead of overflowing the header; callers never need their own wrapper.
// Optional `status` sits on the title's row, left of the aside. Below 900px
// it wraps with the title, not over the actions. Omitting it keeps the
// original title/aside DOM.

interface PageHeaderProps
  extends Omit<React.ComponentProps<"header">, "title"> {
  title: React.ReactNode
  /** Optional stacked subtitle rendered directly beneath the page `<h1>`. */
  description?: React.ReactNode
  /** Small muted meta text, e.g. "Newest first · last 8 hours". */
  meta?: React.ReactNode
  /** Page-level actions (Buttons). */
  actions?: React.ReactNode
  /** Optional status on the title row, left of the aside. */
  status?: React.ReactNode
  /** Optional id for the `<h1>` (aria-labelledby targets). */
  titleId?: string
}

function PageHeader({
  title,
  description,
  meta,
  actions,
  status,
  titleId,
  className,
  ...props
}: PageHeaderProps) {
  const titleClassName =
    "min-w-0 font-display text-2xl leading-tight font-semibold tracking-tight break-words text-foreground"
  const hasAside = Boolean(meta || actions)
  const titleBlock = description ? (
    <div
      data-slot="page-header-heading-stack"
      className={cn(
        "min-w-0 space-y-1.5",
        hasAside &&
          "@min-[900px]/page-header:max-w-2/3 @min-[900px]/page-header:shrink-0",
      )}
    >
      {status ? (
        <div
          data-slot="page-header-title-group"
          className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2"
        >
          <h1 id={titleId} className={titleClassName}>
            {title}
          </h1>
          <div data-slot="page-header-status" className="shrink-0">
            {status}
          </div>
        </div>
      ) : (
        <h1 id={titleId} className={titleClassName}>
          {title}
        </h1>
      )}
      <p
        data-slot="page-header-description"
        className="max-w-[74ch] text-pretty text-sm leading-6 text-muted-foreground"
      >
        {description}
      </p>
    </div>
  ) : status ? (
    <div
      data-slot="page-header-title-group"
      className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2 @min-[900px]/page-header:max-w-2/3 @min-[900px]/page-header:shrink-0"
    >
      <h1 id={titleId} className={titleClassName}>
        {title}
      </h1>
      <div data-slot="page-header-status" className="shrink-0">
        {status}
      </div>
    </div>
  ) : (
    <h1
      id={titleId}
      className={cn(
        titleClassName,
        "@min-[900px]/page-header:max-w-2/3 @min-[900px]/page-header:shrink-0",
      )}
    >
      {title}
    </h1>
  )
  return (
    <header
      data-slot="page-header"
      className={cn("@container/page-header w-full min-w-0", className)}
      {...props}
    >
      <div className="flex min-w-0 flex-col gap-2 @min-[900px]/page-header:flex-row @min-[900px]/page-header:items-center @min-[900px]/page-header:justify-between @min-[900px]/page-header:gap-6">
        {titleBlock}
        {hasAside ? (
          <div
            data-slot="page-header-aside"
            className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2 @min-[900px]/page-header:flex-1 @min-[900px]/page-header:justify-end"
          >
            {meta ? (
              <p
                data-slot="page-header-meta"
                className="min-w-0 text-xs text-muted-foreground"
              >
                {meta}
              </p>
            ) : null}
            {actions ? (
              <div
                data-slot="page-header-actions"
                className="flex min-w-0 max-w-full shrink-0 flex-wrap items-center gap-2"
              >
                {actions}
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
    </header>
  )
}

export { PageHeader }
export type { PageHeaderProps }
