import { useId, useState, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";

interface AccordionProps {
  title: string;
  subtitle?: string;
  icon?: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
}

/**
 * Expandable accordion using a 180-degree synced Flipping Chevron and
 * Ease-Out Resize (`cubic-bezier(0.22, 1, 0.36, 1)`, 260ms).
 * Keeps button inside heading element for clean keyboard & screen reader semantics.
 */
export function Accordion({
  title,
  subtitle,
  icon,
  defaultOpen = false,
  children,
}: AccordionProps) {
  const [open, setOpen] = useState(defaultOpen);
  const panelId = useId();

  return (
    <div className={`accordion ${open ? "is-open" : ""}`}>
      <h3 className="accordion-heading">
        <button
          type="button"
          className="accordion-trigger"
          aria-expanded={open}
          aria-controls={panelId}
          onClick={() => setOpen((v) => !v)}
        >
          <span className="accordion-title-group">
            {icon && <span className="icon-badge">{icon}</span>}
            <span className="accordion-copy">
              <span className="accordion-title">{title}</span>
              {subtitle && <span className="accordion-subtitle">{subtitle}</span>}
            </span>
          </span>
          <ChevronDown
            size={16}
            strokeWidth={2}
            className="accordion-chevron"
            aria-hidden="true"
          />
        </button>
      </h3>
      <div
        id={panelId}
        className="accordion-collapse"
        role="region"
        aria-hidden={!open}
      >
        <div className="accordion-inner">{children}</div>
      </div>
    </div>
  );
}
