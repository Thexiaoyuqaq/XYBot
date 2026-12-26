import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const project = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const output = 'src/snowluma/catalog.rs';
const usage = 'Usage: node tools/generate_snowluma.mjs [--check] [SDK_PATH]';

function tokenize(source) {
    const tokens = source.match(/\/\/[^\r\n]*|\/\*[\s\S]*?\*\/|'(?:\\[\s\S]|[^'\\])*'|"(?:\\[\s\S]|[^"\\])*"|`(?:\\[\s\S]|[^`\\])*`|[A-Za-z_$][\w$]*|\S/g) ?? [];
    return tokens.filter(token => !token.startsWith('//') && !token.startsWith('/*'));
}

function declaration(tokens, file, header) {
    const prefix = header.split(' ');
    const fail = message => { throw new Error(`${file} (${header}): ${message}`); };
    let cursor = -1;
    for (let i = 0; i <= tokens.length - prefix.length; i++) {
        if (prefix.every((token, offset) => tokens[i + offset] === token)) {
            if (cursor !== -1) fail('duplicate declaration');
            cursor = i + prefix.length;
        }
    }
    if (cursor === -1) fail('declaration missing');

    return {
        fail,
        take() {
            const token = tokens[cursor++];
            if (token === undefined) fail('unexpected end of file');
            return token;
        },
        accept(token) {
            if (tokens[cursor] !== token) return false;
            cursor++;
            return true;
        },
        expect(expected) {
            const token = this.take();
            if (token !== expected) fail(`expected ${JSON.stringify(expected)}, found ${JSON.stringify(token)}`);
        },
    };
}

function wireName(reader, token, allowIdentifier = false) {
    const literal = /^(['"])([A-Za-z0-9_.-]+)\1$/.exec(token);
    const name = literal?.[2] ?? (allowIdentifier ? token : '');
    if (!/^\.?[A-Za-z_][A-Za-z0-9_.-]*$/.test(name)) {
        reader.fail(`expected a plain wire action name, found ${JSON.stringify(token)}`);
    }
    return name;
}

function catalogNames(source) {
    const reader = declaration(tokenize(source), 'src/actions.ts', 'export const SNOWLUMA_ACTIONS =');
    const names = [];
    reader.expect('[');
    while (!reader.accept(']')) {
        names.push(wireName(reader, reader.take()));
        if (!reader.accept(',')) {
            reader.expect(']');
            break;
        }
    }
    reader.expect('as');
    reader.expect('const');
    return names;
}

function typeMapNames(source) {
    const reader = declaration(tokenize(source), 'src/types/actions.ts', 'export interface SnowLumaActionMap');
    const names = [];
    reader.expect('{');
    while (!reader.accept('}')) {
        names.push(wireName(reader, reader.take(), true));
        reader.expect(':');
        reader.expect('{');
        for (let depth = 1; depth > 0;) {
            const token = reader.take();
            if (token === '{') depth++;
            if (token === '}') depth--;
        }
        if (!reader.accept(';') && !reader.accept(',')) {
            reader.expect('}');
            break;
        }
    }
    return names;
}

function streamNames(source) {
    const tokens = tokenize(source);
    const readUnion = (alias, expand) => {
        const reader = declaration(tokens, 'src/types/streaming.ts', `export type ${alias} =`);
        const names = [];
        reader.accept('|');
        do {
            const token = reader.take();
            if (expand && token === 'DownloadStreamAction') {
                names.push(...readUnion(token, false));
            } else {
                names.push(wireName(reader, token));
            }
        } while (reader.accept('|'));
        reader.expect(';');
        return names;
    };
    return readUnion('SnowLumaStreamAction', true);
}

function unique(names, label) {
    if (names.length === 0) throw new Error(`${label} is empty`);
    const seen = new Set();
    for (const name of names) {
        if (seen.has(name)) throw new Error(`Duplicate action ${JSON.stringify(name)} in ${label}`);
        seen.add(name);
    }
    return seen;
}

function difference(names, other) {
    return [...names].filter(name => !other.has(name)).sort();
}

function render(version, catalog, streaming) {
    const rows = [];
    const streamConstants = [];
    const used = new Set();
    for (const name of [...catalog].sort()) {
        const base = name === '_' ? 'UNDERSCORE' : name
            .replace(/^\./, 'DOT_')
            .replaceAll('.', '_DOT_')
            .replaceAll('-', '_DASH_')
            .toUpperCase();
        let constant = base;
        for (let suffix = 2; used.has(constant); suffix++) {
            constant = `${base}_${suffix}`;
        }
        used.add(constant);
        const isStream = streaming.has(name);
        rows.push(`    ${constant} => (${JSON.stringify(name)}, ${isStream}),`);
        if (isStream) streamConstants.push(`    actions::${constant},`);
    }
    return `pub const SDK_VERSION: &str = ${JSON.stringify(version)};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActionDescriptor {
    pub name: &'static str,
    pub streaming: bool,
}

macro_rules! define_catalog {
    ($($constant:ident => ($name:literal, $streaming:literal)),+ $(,)?) => {
        pub mod actions {
            $(pub const $constant: &str = $name;)+
        }

        pub const SNOWLUMA_ACTIONS: &[&str] = &[$(actions::$constant),+];

        pub static ACTION_CATALOG: &[ActionDescriptor] = &[
            $(ActionDescriptor { name: actions::$constant, streaming: $streaming }),+
        ];
    };
}

define_catalog! {
${rows.join('\n')}
}

pub const SNOWLUMA_STREAM_ACTIONS: &[&str] = &[
${streamConstants.join('\n')}
];

pub fn action_descriptor(action: &str) -> Option<&'static ActionDescriptor> {
    ACTION_CATALOG
        .binary_search_by(|descriptor| descriptor.name.cmp(action))
        .ok()
        .map(|index| &ACTION_CATALOG[index])
}

pub fn is_snowluma_action(action: &str) -> bool {
    action_descriptor(action).is_some()
}

pub fn is_snowluma_stream_action(action: &str) -> bool {
    action_descriptor(action).is_some_and(|descriptor| descriptor.streaming)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_unique_and_round_trip() {
        assert_eq!(SNOWLUMA_ACTIONS.len(), ACTION_CATALOG.len());
        assert!(SNOWLUMA_ACTIONS.windows(2).all(|pair| pair[0] < pair[1]));
        for (&name, descriptor) in SNOWLUMA_ACTIONS.iter().zip(ACTION_CATALOG) {
            assert_eq!(name, descriptor.name);
            assert_eq!(action_descriptor(name), Some(descriptor));
            assert!(is_snowluma_action(name));
        }
    }

    #[test]
    fn lookup_keeps_case_and_prefixes() {
        assert_eq!(action_descriptor(""), None);
        for &name in SNOWLUMA_ACTIONS {
            let uppercase = name.to_ascii_uppercase();
            let unprefixed = name.trim_start_matches(&['.', '_'][..]);
            for variant in [uppercase.as_str(), unprefixed] {
                assert_eq!(
                    action_descriptor(variant).map(|descriptor| descriptor.name),
                    SNOWLUMA_ACTIONS.contains(&variant).then_some(variant),
                );
            }
        }
    }

    #[test]
    fn stream_flags_match_the_stream_names() {
        let streaming: Vec<_> = ACTION_CATALOG
            .iter()
            .filter(|descriptor| descriptor.streaming)
            .map(|descriptor| descriptor.name)
            .collect();
        assert_eq!(streaming.as_slice(), SNOWLUMA_STREAM_ACTIONS);
        for &name in SNOWLUMA_ACTIONS {
            assert_eq!(
                is_snowluma_stream_action(name),
                SNOWLUMA_STREAM_ACTIONS.contains(&name),
            );
        }
        assert!(!is_snowluma_stream_action(""));
    }
}
`;
}

function writeCatalog(path, text) {
    const directory = dirname(path);
    mkdirSync(directory, { recursive: true });
    const staging = mkdtempSync(join(directory, '.generate-snowluma-'));
    try {
        const pending = join(staging, 'catalog.rs');
        writeFileSync(pending, text, 'utf8');
        renameSync(pending, path);
    } finally {
        rmSync(staging, { recursive: true });
    }
}

function main() {
    const { values, positionals } = parseArgs({
        options: { check: { type: 'boolean' }, help: { type: 'boolean' } },
        allowPositionals: true,
    });
    if (values.help) {
        console.log(usage);
        return;
    }
    if (positionals.length > 1) throw new Error(usage);

    const sdk = positionals[0] === undefined ? resolve(project, '../sdk') : resolve(positionals[0]);
    const readSdk = file => readFileSync(join(sdk, file), 'utf8');
    const { version } = JSON.parse(readSdk('package.json').replace(/^\uFEFF/, ''));
    if (typeof version !== 'string' || !/^\d+\.\d+\.\d+(?:-[A-Za-z0-9.-]+)?(?:\+[A-Za-z0-9.-]+)?$/.test(version)) {
        throw new Error('Expected an SDK version in package.json');
    }
    const catalog = unique(catalogNames(readSdk('src/actions.ts')), 'SNOWLUMA_ACTIONS');
    const map = unique(typeMapNames(readSdk('src/types/actions.ts')), 'SnowLumaActionMap');
    const streaming = unique(streamNames(readSdk('src/types/streaming.ts')), 'SnowLumaStreamAction');

    const catalogOnly = difference(catalog, map);
    const mapOnly = difference(map, catalog);
    if (catalogOnly.length || mapOnly.length) {
        throw new Error(`Catalog and type map keys differ (catalog only: ${catalogOnly.join(', ') || 'none'}; type map only: ${mapOnly.join(', ') || 'none'})`);
    }
    const missingStreams = difference(streaming, catalog);
    if (missingStreams.length) {
        throw new Error(`Stream actions missing from the catalog: ${missingStreams.join(', ')}`);
    }

    const path = join(project, output);
    const generated = render(version, catalog, streaming);
    let current;
    try {
        current = readFileSync(path, 'utf8');
    } catch (error) {
        if (error.code !== 'ENOENT') throw error;
    }
    if (current !== generated) {
        if (values.check) {
            const state = current === undefined ? 'missing' : 'out of date';
            throw new Error(`${output} is ${state}. Run the generator without --check to regenerate it.`);
        }
        writeCatalog(path, generated);
    }
    const status = current === generated ? 'Verified' : 'Generated';
    console.log(`${status} ${output} for SDK ${version} (${catalog.size} actions, ${map.size} type map keys, ${streaming.size} stream actions).`);
}

try {
    main();
} catch (error) {
    console.error(error.message);
    process.exitCode = 1;
}
