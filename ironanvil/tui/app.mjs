import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {pathToFileURL} from 'node:url';
import React, {createElement as h, useEffect, useReducer, useState} from 'react';
import {Box, Static, Text, render, useApp, useCursor, useInput, usePaste, useWindowSize} from 'ink';
import {Keyboard, viewport} from './keyboard.mjs';

const colors = {user: 'cyan', notice: 'gray', prompt: 'yellow', title: 'green'};
const clean = value => value.replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/gu, '');

export function App({backend}) {
    const {exit} = useApp();
    const {columns} = useWindowSize();
    const {setCursorPosition} = useCursor();
    const [, redraw] = useReducer(n => n + 1, 0);
    const [items, append] = useReducer((list, item) => [...list, item], []);
    const [model, setModel] = useState('');
    const [tail, setTail] = useState('');
    const [keyboard] = useState(() => new Keyboard(
        event => backend.stdin.write(JSON.stringify(event) + '\n'),
        (kind, text) => append({kind, text}),
        () => exit(),
    ));

    useEffect(() => {
        let partial = '';
        const lines = createInterface({input: backend.stdout, crlfDelay: Infinity});
        const finish = () => {
            if (partial) append({kind: 'assistant', text: partial});
            partial = '';
            setTail('');
        };
        const receive = line => {
            try {
                const event = JSON.parse(line);
                switch (event.type) {
                    case 'session':
                        append({kind: 'title', text: 'IronAnvil · ' + clean(event.model) + ' · ' + event.id});
                        break;
                    case 'chunk': {
                        const parts = (partial + clean(event.text)).split('\n');
                        partial = parts.pop();
                        if (parts.length) append({kind: 'assistant', text: parts.join('\n')});
                        setTail(partial);
                        break;
                    }
                    case 'end':
                        finish();
                        break;
                    case 'notice':
                        finish();
                        append({kind: 'notice', text: clean(event.text)});
                        break;
                    case 'prompt':
                        finish();
                        keyboard.prompt = {...event, field: {text: '', cursor: 0}};
                        append({kind: 'prompt', text: clean(event.label)});
                        break;
                    case 'ready':
                        finish();
                        setModel(clean(event.model));
                        keyboard.ready();
                        break;
                    default:
                        throw new Error('Unrecognized IronAnvil event');
                }
                redraw();
            } catch (error) {
                exit(error);
            }
        };
        const closed = code => {
            finish();
            exit(code === 0 ? undefined : new Error('IronAnvil backend disconnected'));
        };
        lines.on('line', receive);
        backend.on('close', closed);
        backend.on('error', exit);
        backend.stdin.on('error', exit);
        if (backend.exitCode !== null) closed(backend.exitCode);
        return () => {
            lines.close();
            backend.off('close', closed);
            backend.off('error', exit);
            if (backend.stdin.writable) backend.stdin.end(JSON.stringify({type: 'exit'}) + '\n');
        };
    }, [backend, exit, keyboard]);

    useInput((ch, key) => {
        keyboard.key(ch, key);
        redraw();
    });
    usePaste(text => {
        keyboard.paste(text);
        redraw();
    });

    const {busy, queue, draft, prompt, stopping, exitUntil} = keyboard;
    const armed = Date.now() < exitUntil;
    useEffect(() => {
        if (!armed) return;
        const timer = setTimeout(redraw, exitUntil - Date.now() + 1);
        return () => clearTimeout(timer);
    }, [armed, exitUntil]);

    const prefix = prompt ? '? ' : '❯ ';
    const field = viewport(prompt?.field ?? draft, Math.max(1, columns - 3));
    setCursorPosition(prompt?.confirm || stopping ? undefined : {x: 2 + field.x, y: tail ? 1 : 0});
    const hints = armed ? 'Ctrl+C again to exit'
        : prompt?.confirm ? 'Y approve · N / Enter / Esc deny'
        : prompt ? 'Enter answer · Esc skip'
        : stopping ? 'Interrupting…'
        : busy ? 'Working · Enter queue · Esc ' + (queue.length ? 'clear queue (' + queue.length + ')' : 'interrupt')
        : '/help · ↑↓ history · Ctrl+D exit';

    return h(Box, {flexDirection: 'column'},
        h(Static, {items}, (item, key) => h(Text, {key, color: colors[item.kind]},
            (item.kind === 'user' ? '❯ ' : '') + item.text)),
        tail && h(Text, {wrap: 'truncate-start'}, tail),
        h(Text, {wrap: 'truncate-end'},
            h(Text, {color: prompt ? 'yellow' : 'cyan', bold: true}, prefix),
            prompt?.confirm ? 'Approve? [y/N]' : field.text),
        h(Text, {dimColor: true, wrap: 'truncate-end'}, hints + (model ? ' · ' + model : '')),
    );
}

async function main() {
    const [binary, ...args] = process.argv.slice(2);
    const backend = spawn(binary, ['--ink-backend', ...args], {stdio: ['pipe', 'pipe', 'inherit']});
    const app = render(h(App, {backend}), {exitOnCtrlC: false, interactive: true});
    try {
        await app.waitUntilExit();
    } finally {
        if (!backend.stdin.destroyed && !backend.stdin.writableEnded) backend.stdin.end();
        const timer = setTimeout(() => backend.kill(), 1500);
        timer.unref();
    }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    await main();
}
