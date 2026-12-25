import stringWidth from 'string-width';

const graphemes = new Intl.Segmenter(undefined, {granularity: 'grapheme'});
const empty = () => ({text: '', cursor: 0});

function previous({text, cursor}) {
    return graphemes.segment(text).containing(cursor - 1)?.index ?? 0;
}

function next({text, cursor}) {
    const part = graphemes.segment(text).containing(cursor);
    return part ? part.index + part.segment.length : text.length;
}

function insert(field, value) {
    const {text, cursor} = field;
    field.text = text.slice(0, cursor) + value + text.slice(cursor);
    field.cursor += value.length;
}

// Keep the actual terminal cursor beside the composing character, including CJK
// and combined emoji, even when the draft scrolls beyond a terminal row.
export function viewport(field, width) {
    const {text, cursor} = field;
    const parts = graphemes.segment(text);
    let start = cursor;
    let x = 0;
    while (start > 0) {
        const part = parts.containing(start - 1);
        const cells = stringWidth(part.segment === '\n' ? '↵' : part.segment);
        if (x + cells >= width) break;
        start = part.index;
        x += cells;
    }
    return {x, text: text.slice(start, cursor + width * 4).replaceAll('\n', '↵')};
}

function edit(field, ch, key) {
    if (key.home || (key.ctrl && ch === 'a')) field.cursor = 0;
    else if (key.end || (key.ctrl && ch === 'e')) field.cursor = field.text.length;
    else if (key.leftArrow) field.cursor = previous(field);
    else if (key.rightArrow) field.cursor = next(field);
    else if (key.backspace || (key.ctrl && ch === 'h')) {
        const start = previous(field);
        field.text = field.text.slice(0, start) + field.text.slice(field.cursor);
        field.cursor = start;
    } else if (key.delete || (key.ctrl && ch === 'd')) {
        field.text = field.text.slice(0, field.cursor) + field.text.slice(next(field));
    } else if (key.ctrl && ch === 'u') {
        field.text = field.text.slice(field.cursor);
        field.cursor = 0;
    } else if (key.ctrl && ch === 'k') {
        field.text = field.text.slice(0, field.cursor);
    } else if (key.return && (key.shift || key.meta)) {
        insert(field, '\n');
    } else if (ch && !key.ctrl && !key.meta && !key.super && !key.hyper && !key.tab) {
        insert(field, ch.replace(/[\u0000-\u001f\u007f-\u009f]/gu, ''));
    }
}

// Ink can deliver several keys in the same render. Apply them synchronously so
// Enter always submits the latest draft and a question consumes exactly one reply.
export class Keyboard {
    draft = empty();
    history = [];
    queue = [];
    busy = true;
    prompt = null;
    exitUntil = 0;
    stopping = false;

    constructor(send, log, exit) {
        this.send = send;
        this.log = log;
        this.exit = exit;
    }

    ready() {
        this.busy = false;
        this.stopping = false;
        this.prompt = null;
        if (this.queue.length) this.submit(this.queue.shift());
    }

    submit(text) {
        if (text === '/exit' || text === '/quit') return this.exit();
        this.busy = true;
        this.log('user', text);
        this.send({type: 'submit', text});
    }

    answer(text) {
        const {id, confirm} = this.prompt;
        this.prompt = null;
        this.log('user', confirm ? (text === 'y' ? 'Yes' : 'No') : text || '(skipped)');
        this.send({type: 'answer', id, text});
    }

    paste(text) {
        if (this.stopping || this.prompt?.confirm) return;
        const clean = text.replace(/\r\n?/g, '\n').replace(/\t/g, '    ')
            .replace(/[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/gu, '');
        insert(this.prompt?.field ?? this.draft, clean);
    }

    clearDraft() {
        this.draft = empty();
        this.historyIndex = undefined;
        this.scratch = undefined;
    }

    key(ch, key) {
        if (key.eventType === 'release' || ch === '[I' || ch === '[O') return;
        if (key.ctrl && ch === 'c') {
            if (key.eventType === 'repeat') return;
            if (Date.now() < this.exitUntil) return this.exit();
            this.exitUntil = Date.now() + 2000;
            this.queue = [];
            if (this.busy) this.cancel();
            else this.clearDraft();
            return;
        }
        if (this.stopping) return;
        this.exitUntil = 0;
        // Some terminals coalesce the final IME commit and Enter into one
        // raw input event. Never interpret that event as approval.
        if (ch.length > 1 && /[\r\n]/.test(ch)) {
            if (this.prompt?.confirm) return;
            if (/^[^\r\n]+\r$/.test(ch)) {
                this.paste(ch.slice(0, -1));
                this.key('', {return: true});
            } else {
                this.paste(ch);
            }
            return;
        }
        if (this.prompt) {
            if (this.prompt.confirm) {
                // A paste or an unrelated key cannot grant permission.
                if (key.return || key.escape || ch === 'n' || ch === 'N') this.answer('n');
                else if ((ch === 'y' || ch === 'Y') && !key.ctrl && !key.meta && key.eventType !== 'repeat') this.answer('y');
            } else if (key.escape) this.answer('');
            else if (key.return && !key.shift && !key.meta) this.answer(this.prompt.field.text.trim());
            else edit(this.prompt.field, ch, key);
            return;
        }
        if (key.escape) {
            if (this.queue.length) this.queue = [];
            else if (this.busy) this.cancel();
            else this.clearDraft();
            return;
        }
        if (key.ctrl && ch === 'd' && !this.draft.text && !this.busy) return this.exit();
        if (key.upArrow || key.downArrow) {
            if (this.historyIndex === undefined) {
                if (key.downArrow || !this.history.length) return;
                this.scratch = this.draft;
                this.historyIndex = this.history.length;
            }
            this.historyIndex = Math.max(0, this.historyIndex + (key.upArrow ? -1 : 1));
            if (this.historyIndex === this.history.length) {
                this.draft = this.scratch;
                this.historyIndex = undefined;
            } else {
                const text = this.history[this.historyIndex];
                this.draft = {text, cursor: text.length};
            }
            return;
        }
        if (key.return && !key.shift && !key.meta) {
            const text = this.draft.text.trim();
            if (!text) return;
            this.clearDraft();
            if (this.history.at(-1) !== text) this.history.push(text);
            if (this.busy) this.queue.push(text);
            else this.submit(text);
            return;
        }
        edit(this.draft, ch, key);
    }

    cancel() {
        this.stopping = true;
        this.prompt = null;
        this.send({type: 'cancel'});
    }
}
