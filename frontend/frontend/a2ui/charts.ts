// currency-charts catalog (BarChart, LineChart) for A2UI 1.0, as Lit elements.
// The catalog id and props match src/charts_catalog_v1_0.json in the Rust agent.

import { html, svg, nothing } from 'lit';
import { z } from 'zod';
import { A2uiLitElement } from '@a2ui/lit';
import { Catalog } from '@a2ui/web_core';

export const CHARTS_CATALOG_ID = 'https://a2ui.org/catalog/currency-charts/v1/catalog.json';

const chartProps = z.object({
    title: z.string().optional(),
    labels: z.array(z.string()),
    values: z.array(z.number()),
    color: z.string().optional(),
});
type ChartProps = z.infer<typeof chartProps>;

const BarChartApi = { name: 'BarChart', schema: chartProps };
const LineChartApi = { name: 'LineChart', schema: chartProps };

/** Lowest point drawn: a little under the minimum so small moves stay visible. */
function scale(values: number[]) {
    const min = Math.min(...values);
    const max = Math.max(...values);
    const range = max - min;
    const baseline = range > 1e-5 ? min - range * 0.15 : min * 0.9;
    const denom = max - baseline > 0 ? max - baseline : 1;
    return { range, baseline, denom };
}

function title(text?: string) {
    return text ? html`<h5 class="ci-chart-title">${text}</h5>` : nothing;
}

export class CurrencyBarChartElement extends A2uiLitElement<typeof BarChartApi> {
    static tagName = 'ci-bar-chart';
    protected override readonly api = BarChartApi;

    override render() {
        const props = this.controller?.props as ChartProps | undefined;
        if (!props) return nothing;
        const { labels, values } = props;
        const color = props.color || '#10b981';
        const { range, baseline, denom } = scale(values);
        return html`<div class="ci-chart">
            ${title(props.title)}
            <div class="ci-bars">
                ${labels.map((label, i) => {
                    const v = values[i] ?? 0;
                    const pct = range > 0 ? ((v - baseline) / denom) * 100 : 100;
                    return html`<div class="ci-bar-col">
                        <span class="ci-bar-value">${v.toFixed(4)}</span>
                        <div class="ci-bar" style="height:${pct}%;background:${color}" title=${String(v)}></div>
                        <span class="ci-bar-label">${label}</span>
                    </div>`;
                })}
            </div>
        </div>`;
    }
}

export class CurrencyLineChartElement extends A2uiLitElement<typeof LineChartApi> {
    static tagName = 'ci-line-chart';
    protected override readonly api = LineChartApi;

    override render() {
        const props = this.controller?.props as ChartProps | undefined;
        if (!props) return nothing;
        const { labels, values } = props;
        const color = props.color || '#3b82f6';
        if (labels.length < 2 || values.length < 2) {
            return html`<div class="ci-chart">${title(props.title)}<p>Not enough data points for a line chart.</p></div>`;
        }
        const { baseline, denom } = scale(values);
        const width = 350, height = 150, padX = 25, padY = 20;
        const pts = values.map((v, i) => ({
            x: padX + (i / (values.length - 1)) * (width - 2 * padX),
            y: height - padY - ((v - baseline) / denom) * (height - 2 * padY),
        }));
        const line = pts.map((p, i) => `${i ? 'L' : 'M'} ${p.x} ${p.y}`).join(' ');
        const area = `M ${pts[0].x} ${height - padY} ${pts.map(p => `L ${p.x} ${p.y}`).join(' ')} L ${pts[pts.length - 1].x} ${height - padY} Z`;
        const gradId = `ci-grad-${this.domId}`;
        // Label every point when there are few; otherwise about six evenly spaced.
        const every = Math.max(1, Math.ceil(labels.length / 6));
        return html`<div class="ci-chart">
            ${title(props.title)}
            <svg viewBox="0 0 ${width} ${height}" class="ci-line-svg" role="img"
                 aria-label=${props.title || 'Exchange rate history'}>
                <defs>${svg`<linearGradient id=${gradId} x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0%" stop-color=${color} stop-opacity="0.25"></stop>
                    <stop offset="100%" stop-color=${color} stop-opacity="0"></stop>
                </linearGradient>`}</defs>
                ${[0, 1, 2, 3].map(i => {
                    const y = padY + (i / 3) * (height - 2 * padY);
                    return svg`<line x1=${padX} y1=${y} x2=${width - padX} y2=${y} class="ci-grid"></line>`;
                })}
                ${svg`<path d=${area} fill="url(#${gradId})"></path>`}
                ${svg`<path d=${line} stroke=${color} stroke-width="2.5" fill="none" stroke-linecap="round" stroke-linejoin="round"></path>`}
                ${pts.map((p, i) => svg`
                    <circle cx=${p.x} cy=${p.y} r="3.5" fill="#fff" stroke=${color} stroke-width="2">
                        <title>${labels[i]}: ${values[i]}</title>
                    </circle>
                    ${i % every === 0 || i === pts.length - 1 ? svg`
                        <text x=${p.x} y=${height - 5} text-anchor="middle" class="ci-axis">${labels[i]}</text>
                        <text x=${p.x} y=${p.y - 7} text-anchor="middle" class="ci-point">${values[i].toFixed(4)}</text>` : nothing}`)}
            </svg>
        </div>`;
    }
}

const BarChart = { ...BarChartApi, tagName: CurrencyBarChartElement.tagName, element: CurrencyBarChartElement };
const LineChart = { ...LineChartApi, tagName: CurrencyLineChartElement.tagName, element: CurrencyLineChartElement };

export const chartsCatalog = new Catalog(CHARTS_CATALOG_ID, '1.0', [BarChart, LineChart] as any);
