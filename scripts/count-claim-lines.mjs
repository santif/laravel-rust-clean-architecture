// Physical Rust lines in the two implementations compared in the article.
// Anchors refer to named items so moving a comment does not change the scope.
import { readFileSync, readdirSync } from 'node:fs';

const root = new URL('../', import.meta.url);
const source = (path) => readFileSync(new URL(path, root), 'utf8');

function lines(path, from, until) {
    const code = source(path);
    function position(marker) {
        const offset = code.indexOf(marker);
        if (offset < 0) throw new Error(`Missing ${marker} in ${path}`);
        return offset;
    }
    const start = from ? position(from) : 0;
    const end = until ? position(until) : code.length;
    if (start >= end) throw new Error(`Invalid scope in ${path}`);

    // rustfmt puts each top-level import, re-export or module declaration on its own line(s).
    const body = code.slice(start, end).replace(/^(?:pub )?(?:use|mod) [^;]+;/gm, '');
    return countLines(body);
}

function countLines(body) {
    return body.split('\n').filter((line) => line.trim() && !line.trimStart().startsWith('//')).length;
}

// Count only the domain conversion inside a shared impl, through its rustfmt-indented closing brace.
function methodLines(path, name) {
    const method = source(path).match(new RegExp('^    pub fn ' + name + '\\(.*?^    }$', 'ms'));
    if (!method) throw new Error('Missing method ' + name + ' in ' + path);
    return countLines(method[0]);
}

function crate(name) {
    const dir = `crates/${name}/src`;
    return readdirSync(new URL(dir, root))
        .filter((file) => file.endsWith('.rs') && file !== 'queries.rs')
        .reduce((total, file) => total + lines(`${dir}/${file}`), 0);
}

const claims = 'src/http/handlers/claims.rs';
const reviews = 'src/http/handlers/reviews.rs';
const errors = 'src/http/errors.rs';
const services = 'src/infrastructure/services.rs';
const commandServices = '#[singleton(as = dyn ClaimStore)]';
const queryServices = '#[singleton(as = dyn ClaimQueries)]';
const input = '#[laravel::input]';
const index = '#[laravel::auth::page(home)]';

// Assign types and conversions used in both paths to commands once.
const commands = [
    crate('domain'),
    crate('application'),
    lines('src/infrastructure/claims/record.rs', '#[derive(Fill)]') +
        lines('src/infrastructure/claims/store.rs') +
        lines('src/infrastructure/claims/mod.rs') +
        lines('src/infrastructure/clock.rs') +
        methodLines('src/infrastructure/users.rs', 'employee') +
        methodLines('src/config/expenses.rs', 'policy') +
        lines('src/infrastructure/events.rs', 'pub(super) async fn publish', '#[model]') +
        lines(services, commandServices, queryServices),
    lines(claims, input, index) +
        lines(claims, 'pub async fn store', 'pub async fn show') +
        lines(reviews, input, 'pub async fn index') +
        lines(reviews, 'pub async fn approve') +
        lines(errors, undefined, 'pub fn query'),
];
const queries = [
    0,
    lines('crates/application/src/queries.rs'),
    lines('src/infrastructure/claims/queries.rs') + lines(services, queryServices),
    lines(claims, index, 'pub async fn create') +
        lines(claims, 'pub async fn show') +
        lines(reviews, 'pub async fn index', 'pub async fn approve') +
        lines(errors, 'pub fn query') +
        lines('src/http/views.rs'),
];
const baselineCommands = lines('tests/baseline/mod.rs', input);
const baselineQueries = lines('tests/baseline/reads.rs');

const sum = (values) => values.reduce((total, n) => total + n, 0);
const line = (label, ...cells) =>
    label.padEnd(16) + cells.map((cell, i) => '  ' + String(cell).padStart([8, 7, 5][i])).join('');
const row = (label, writes, reads) => line(label, writes, reads, writes + reads);
const ratio = (a, b) => (a / b).toFixed(2) + '×';
const table = [
    line('Rust source', 'Commands', 'Queries', 'Total'),
    ...['Domain', 'Application', 'Infrastructure', 'HTTP'].map((name, i) => row(name, commands[i], queries[i])),
    '',
    row('Layered', sum(commands), sum(queries)),
    row('Direct handlers', baselineCommands, baselineQueries),
    '',
    line(
        'Layered / direct',
        ratio(sum(commands), baselineCommands),
        ratio(sum(queries), baselineQueries),
        ratio(sum(commands) + sum(queries), baselineCommands + baselineQueries),
    ),
].join('\n');
console.log(table);
if (process.argv.includes('--check') && !source('docs/clean-architecture-in-laravel-rust.md').includes(table)) {
    console.error('The line count table in the article is out of date.');
    process.exitCode = 1;
}
