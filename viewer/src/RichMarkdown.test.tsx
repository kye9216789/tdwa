import {afterEach, describe, expect, it, vi} from 'vitest';
import {cleanup, render, waitFor} from '@testing-library/react';

const {renderMock} = vi.hoisted(() => ({
  renderMock: vi.fn(),
}));

vi.mock('mermaid', () => ({
  default: {
    initialize: vi.fn(),
    render: renderMock,
  },
}));

import {RichMarkdown} from './RichMarkdown';

afterEach(() => {
  cleanup();
  renderMock.mockReset();
});

describe('RichMarkdown', () => {
  it('renders GFM tables, lists, links, and responsive images', () => {
    const md = [
      '| Key | Status |',
      '| --- | --- |',
      '| CORE-1 | `in_progress` |',
      '',
      '![NURBS Plot](/api/uploads/nurbs.png)',
      '',
      '[A2UI Docs](https://a2ui.org)',
    ].join('\n');

    const {container, getByAltText, getByRole} = render(<RichMarkdown markdown={md} />);

    expect(container.querySelectorAll('table th').length).toBe(2);
    expect(container.querySelector('table td code')?.textContent).toBe('in_progress');

    const img = getByAltText('NURBS Plot') as HTMLImageElement;
    expect(img.getAttribute('src')).toBe('/api/uploads/nurbs.png');
    expect(img.getAttribute('loading')).toBe('lazy');
    expect(img.className).toContain('tdwa-md-img');

    const link = getByRole('link', {name: 'A2UI Docs'});
    expect(link.getAttribute('target')).toBe('_blank');
    expect(link.getAttribute('rel')).toBe('noopener noreferrer');
  });

  it('renders inline and display LaTeX math with KaTeX without crashing on invalid formulas', () => {
    const md = [
      'Inline $E = mc^2$ and block:',
      '',
      '$$',
      'C(u) = \\sum_{i=0}^{n} N_{i,p}(u) P_i',
      '$$',
      '',
      'Malformed: $\\notarealcommand{x}$',
    ].join('\n');

    const {container} = render(<RichMarkdown markdown={md} />);

    expect(container.querySelectorAll('.katex').length).toBeGreaterThanOrEqual(2);
    expect(container.querySelector('.katex-display')).not.toBeNull();
  });

  it('renders mermaid code blocks as SVG outside <pre> and handles syntax errors gracefully', async () => {
    renderMock.mockResolvedValueOnce({
      svg: '<svg data-testid="mermaid-svg"><text>OK</text></svg>',
    });

    const md = '```mermaid\nflowchart LR\n  A --> B\n```';
    const {container} = render(<RichMarkdown markdown={md} />);

    await waitFor(() => {
      expect(container.querySelector('.tdwa-mermaid svg')).not.toBeNull();
    });
    expect(container.querySelector('pre')).toBeNull();

    cleanup();
    renderMock.mockRejectedValueOnce(new Error('Parse error on line 1'));

    const {container: errContainer} = render(
      <RichMarkdown markdown={'```mermaid\nbroken >>>\n```'} />,
    );
    await waitFor(() => {
      expect(errContainer.querySelector('.tdwa-mermaid-error')).not.toBeNull();
    });
    expect(errContainer.textContent).toContain('Parse error on line 1');
  });
});
