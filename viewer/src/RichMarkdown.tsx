import {isValidElement, useEffect, useId, useState, type ReactNode} from 'react';
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import remarkMath from 'remark-math';
import rehypeKatex from 'rehype-katex';
import mermaid from 'mermaid';
import type {MarkdownComponentProps} from '@a2ui/react';

mermaid.initialize({
  startOnLoad: false,
  theme: 'neutral',
  securityLevel: 'strict',
});

let mermaidCounter = 0;

function MermaidBlock({chart}: {chart: string}) {
  const reactId = useId().replace(/[^a-zA-Z0-9_-]/g, '');
  const [svg, setSvg] = useState<string>('');
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    const renderId = `tdwa_mermaid_${reactId}_${++mermaidCounter}`;

    (async () => {
      try {
        const result = await mermaid.render(renderId, chart);
        if (!cancelled) {
          setSvg(result.svg);
          setError(null);
        }
      } catch (err) {
        if (!cancelled) {
          setSvg('');
          setError(err instanceof Error ? err.message : String(err));
        }
        // Clean up any temporary error element Mermaid may have attached to body
        const stale = document.getElementById(`d${renderId}`);
        stale?.remove();
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [chart, reactId]);

  if (error) {
    return (
      <div className="tdwa-mermaid-error">
        <div className="tdwa-mermaid-error-title">Mermaid syntax error: {error}</div>
        <pre>
          <code>{chart}</code>
        </pre>
      </div>
    );
  }

  if (!svg) {
    return <div className="tdwa-mermaid-loading">Rendering diagram...</div>;
  }

  return (
    <div
      className="tdwa-mermaid"
      // Mermaid is configured with securityLevel: 'strict'
      dangerouslySetInnerHTML={{__html: svg}}
    />
  );
}

function extractMermaidSource(children: ReactNode): string | null {
  if (!isValidElement<{className?: string; children?: ReactNode}>(children)) {
    return null;
  }
  const className = children.props?.className ?? '';
  if (!/\blanguage-mermaid\b/i.test(className)) {
    return null;
  }
  return String(children.props?.children ?? '').replace(/\n$/, '');
}

export function RichMarkdown({markdown}: MarkdownComponentProps) {
  return (
    <div className="tdwa-md">
      <Markdown
        remarkPlugins={[remarkGfm, remarkMath]}
        rehypePlugins={[[rehypeKatex, {strict: false, throwOnError: false}]]}
        components={{
          pre: ({children, ...rest}) => {
            const mermaidChart = extractMermaidSource(children);
            if (mermaidChart !== null) {
              return <MermaidBlock chart={mermaidChart} />;
            }
            return <pre {...rest}>{children}</pre>;
          },
          a: ({href, children, ...rest}) => (
            <a href={href} target="_blank" rel="noopener noreferrer" {...rest}>
              {children}
            </a>
          ),
          img: ({src, alt, ...rest}) => (
            <img src={src} alt={alt ?? ''} loading="lazy" className="tdwa-md-img" {...rest} />
          ),
        }}
      >
        {markdown}
      </Markdown>
    </div>
  );
}
