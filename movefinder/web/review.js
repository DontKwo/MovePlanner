const controls = new Set(['done', 'drafts', 'save', 'cancel']);
/** @param {string} id @returns {HTMLElement|null} */
const byId = (id) => document.getElementById(controls.has(id) ? `review.${id}` : id);
/** @param {string} value @returns {string} */
const human = (value) => value.replaceAll('_', ' ');
const money = new Intl.NumberFormat('en-US', { currency: 'USD', style: 'currency' });
const labels = {
  draft: 'Needs approval', approved: 'Approved, unsent', awaiting_confirmation: 'Awaiting confirmation',
  sent: 'Sent or submitted', skipped: 'Skipped',
};
let review;
let activeId = '';
let busy = false;
let noteEdit;
let noteOriginal = '';

/** @param {string} tag @param {string} [text] @param {string} [className] @returns {HTMLElement} */
function element(tag, text = '', className = '') {
  const node = document.createElement(tag);
  node.textContent = text;
  node.className = className;
  return node;
}

/** @param {string} label @param {string} url @returns {HTMLElement} */
function external(label, url) {
  const link = element('a', label, 'external');
  const parsed = new URL(url);
  if (!['http:', 'https:'].includes(parsed.protocol)) return element('span', label);
  link.href = parsed.href;
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
  return link;
}

/** @param {string} text @param {boolean} [error] @returns {void} */
function tell(text, error = false) {
  const notice = byId('notice');
  notice.textContent = text;
  notice.className = error ? 'error' : '';
  if (!error) notice.animate([{opacity: .65}, {opacity: 1}], {duration: matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 160});
}

/** @param {string} path @param {object} [value] @returns {Promise<object>} */
async function request(path, value) {
  const options = {signal: AbortSignal.timeout(8000)};
  if (value) Object.assign(options, {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(value)});
  const pendingRegion = byId('workspace');
  pendingRegion.setAttribute('aria-busy', 'true');
  try {
    const response = await fetch(path, options);
    const result = await response.json();
    if (!response.ok) throw new Error(result.error);
    return result;
  } finally {
    pendingRegion.removeAttribute('aria-busy');
  }
}

/** @param {object} comparison @returns {void} */
function renderResearch({ brief, as_of: asOf, ranked, pending, coverage, modeled_plan: model }) {
  byId('case-name').textContent = brief.name;
  byId('route').textContent = `${brief.origin} to ${brief.destination}`;
  byId('scope').textContent = brief.scope;
  const constraints = [`Compared ${asOf}`];
  if (brief.pickup_not_before) constraints.push(`Pickup from ${brief.pickup_not_before}`);
  if (brief.delivery_not_after) constraints.push(`Deliver by ${brief.delivery_not_after}`);
  if (brief.max_total_cents !== null) constraints.push(`Budget ${money.format(brief.max_total_cents / 100)}`);
  byId('as-of').textContent = constraints.join(' | ');
  const quotes = byId('quotes');
  if (!ranked.length) quotes.append(element('p', 'No comparable written quotes yet.'));
  for (const row of [...ranked, ...pending]) {
    const { provider, total_cents: cents, reasons } = row;
    const entry = element('article', '', 'quote');
    entry.append(element('h3', provider.name));
    const terms = [human(provider.mode), human(provider.role)];
    if (provider.quote) terms.push(human(provider.quote.kind));
    entry.append(element('span', terms.join(' | ')));
    if (cents !== null) entry.append(element('p', money.format(cents / 100), 'amount'));
    if (reasons.length) entry.append(element('p', reasons.join('; '), 'subtle'));
    const links = element('div', '', 'quote-links');
    if (provider.quote) {
      const quote = provider.quote;
      if (quote.pickup_on && quote.delivery_by) entry.append(element('span', `Pickup ${quote.pickup_on}; delivery by ${quote.delivery_by}`));
      const details = element('details');
      details.append(element('summary', 'Quote details'), element('p', quote.source.note));
      const costs = element('dl');
      for (const [category, cost] of Object.entries(quote.costs)) {
        const line = element('div', '', 'field');
        const amount = cost === null ? 'Unconfirmed' : `${quote.currency} ${(cost / 100).toLocaleString('en-US', {minimumFractionDigits: 2})}`;
        line.append(element('dt', category), element('dd', amount));
        costs.append(line);
      }
      details.append(costs);
      entry.append(details);
      links.append(external('Quote evidence', quote.source.url));
    }
    links.append(external('Provider evidence', provider.source.url));
    entry.append(links);
    quotes.append(entry);
  }
  if (model) {
    const estimate = element('section', '', 'quote');
    estimate.append(element('h3', 'Modeled alternative'));
    const winner = model.winner;
    estimate.append(element('p', winner ?
      `${winner.label}: ${money.format(winner.total_usd)}, ${winner.days} days, ${winner.drive_h.toFixed(1)} hours driving.` :
      'No feasible plan under the current scenario constraints.'));
    estimate.append(element('p', 'Planning estimate from the scenario, separate from written provider quotes.', 'subtle'));
    quotes.append(estimate);
  }
  byId('coverage-count').textContent = `(${coverage.length})`;
  const list = byId('coverage');
  if (!coverage.length) list.append(element('li', 'No sources logged yet.'));
  for (const item of coverage) {
    const row = element('li', `${human(item.status)} on ${item.source.checked_on}: ${item.source.note}`);
    row.append(external('Open source', item.source.url));
    list.append(row);
  }
}

/** @param {string} label @param {EventListener} click @param {boolean} [primary] @returns {HTMLButtonElement} */
function button(label, click, primary = false) {
  const control = element('button', label, primary ? 'primary' : '');
  control.type = 'button';
  control.addEventListener('click', click);
  return control;
}

/** @param {string} label @param {HTMLElement} control @returns {HTMLLabelElement} */
function field(label, control) {
  const wrapper = element('label', label);
  wrapper.append(control);
  return wrapper;
}

/** @returns {boolean} */
function noteDirty() {
  return Boolean(noteEdit && noteEdit.value !== noteOriginal);
}

/** @returns {object|undefined} */
function activeDraft() {
  return review.status.drafts.find(item => item.payload.id === activeId);
}

/** @param {object} draft @returns {void} */
function openEditor(draft) {
  if (noteDirty()) {
    tell('Save or undo your note before editing the request.', true);
    return;
  }
  const { payload } = draft;
  const fields = byId('edit-fields');
  fields.replaceChildren();
  const message = element('textarea');
  message.rows = 6;
  message.maxLength = 12000;
  message.value = payload.message;
  const edits = {};
  if (payload.channel === 'email') {
    const subject = element('input');
    subject.value = payload.subject;
    subject.maxLength = 250;
    fields.append(field('Subject', subject));
    edits.subject = subject;
  } else {
    edits.fields = Object.entries(payload.fields).map(([label, value]) => {
      const input = element('input');
      input.value = value;
      input.maxLength = 2000;
      fields.append(field(label, input));
      return [label, input];
    });
  }
  fields.append(field(payload.message_field || 'Message', message));
  byId('edit-error').textContent = '';
  byId('save').onclick = async () => {
    const values = {message: message.value};
    if (edits.subject) values.subject = edits.subject.value;
    if (edits.fields) values.fields = Object.fromEntries(edits.fields.map(([label, input]) => [label, input.value]));
    if (await act('save', {edits: values}, 'Request saved. Approval is required for this version.')) {
      byId('editor').close();
      byId('draft-state')?.focus();
    }
  };
  byId('editor').showModal();
}

/** @param {boolean} value @returns {void} */
function setBusy(value) {
  busy = value;
  for (const id of ['done', 'drafts', 'save', 'cancel']) byId(id).disabled = value;
}

/** @param {string} action @param {object} fields @param {string} message @returns {Promise<boolean>} */
async function act(action, fields, message) {
  if (busy) return false;
  if (action !== 'note' && noteDirty()) {
    tell('Save or undo your note first.', true);
    return false;
  }
  const draft = activeDraft();
  setBusy(true);
  tell('Saving review action.');
  try {
    const result = await request('action', {id: activeId, version: draft.version, action, ...fields});
    review.status = result.status;
    renderDraft(result.link);
    byId('draft-state')?.focus();
    tell(message);
    return true;
  } catch (error) {
    const dialog = byId('editor');
    if (dialog.open) byId('edit-error').textContent = error.message;
    else tell(error.message, true);
    return false;
  } finally {
    setBusy(false);
  }
}

/** @param {object} draft @param {HTMLElement} root @returns {void} */
function renderFields(draft, root) {
  const { payload, state } = draft;
  const fields = element('dl');
  const pairs = payload.channel === 'email' ? [['To', payload.destination], ['Subject', payload.subject]] :
    [['Provider form', payload.destination], ...Object.entries(payload.fields)];
  for (const [label, value] of pairs) {
    const row = element('div', '', 'field');
    row.append(element('dt', label));
    const content = element('dd', value || 'Leave blank');
    if (payload.channel === 'form' && value && label !== 'Provider form' && state === 'awaiting_confirmation') {
      content.append(button(`Copy ${label}`, () => copy(value, label)));
    }
    row.append(content);
    fields.append(row);
  }
  root.append(fields, element('h3', payload.message_field || 'Message'), element('p', payload.message, 'message'));
  if (payload.channel === 'form' && state === 'awaiting_confirmation') root.append(button('Copy message', () => copy(payload.message, 'Message')));
  root.append(external('Verified contact source', payload.contact_source));
}

/** @param {string} value @param {string} label @returns {Promise<void>} */
async function copy(value, label) {
  try {
    await navigator.clipboard.writeText(value);
    tell(`${label} copied.`);
  } catch {
    tell('Clipboard unavailable. Select and copy the text directly.', true);
  }
}

/** @param {object} draft @param {HTMLElement} root @param {string} link @returns {void} */
function renderActions(draft, root, link) {
  const { state, payload } = draft;
  const actions = element('div', '', 'actions');
  if (state === 'draft' || state === 'approved') {
    if (state === 'draft') actions.append(button('Approve request', () => act('approve', {}, 'Approved. Nothing sent.'), true));
    else actions.append(button(payload.channel === 'email' ? 'Open approved email' : 'Open approved form',
      () => act('handoff', {}, 'Handoff recorded. Nothing sent by MovePlanner.'), true));
    actions.append(button('Edit request', () => openEditor(draft)));
    if (state === 'approved') actions.append(button('Revoke approval', () => act('revoke', {}, 'Approval cleared.')));
    actions.append(button('Skip request', () => act('skip', {}, 'Request skipped.')));
  } else if (state === 'skipped') {
    actions.append(button('Restore for review', () => act('restore', {}, 'Request restored without approval.')));
  } else if (state === 'awaiting_confirmation') {
    if (link) {
      const open = payload.channel === 'email' ? element('a', 'Open in mail app', 'button') : external('Open form in browser', link);
      if (payload.channel === 'email') open.href = link;
      actions.append(open);
    }
    const help = payload.channel === 'form'
      ? 'Use the approved fields only. The website may receive values as you type. Check the form before you submit it.'
      : 'Use your moving email account and check the recipient and message before sending.';
    root.append(element('p', review.demo ? 'Demo handoff only. No external form or email opens.' : help, 'subtle'));
    const evidence = element('textarea');
    evidence.rows = 2;
    evidence.maxLength = 2000;
    root.append(field('Confirmation or proof nothing went out', evidence));
    actions.append(button('Record sent', () => act('sent', {evidence: evidence.value}, 'Saved your confirmation.')),
      button('Confirm nothing sent', () => act('not_sent', {evidence: evidence.value}, 'Returned to review. Approval is required again.')));
  }
  root.append(actions);
}

/** @param {string} [link] @returns {void} */
function renderDraft(link = '') {
  const root = byId('draft');
  root.replaceChildren();
  const draft = activeDraft();
  noteEdit = null;
  if (!draft) {
    root.append(element('p', 'No requests staged. The AI can prepare them as research identifies quote gaps.'));
    return;
  }
  const heading = element('h3', labels[draft.state]);
  heading.id = 'draft-state';
  heading.tabIndex = -1;
  root.append(heading);
  renderFields(draft, root);
  renderActions(draft, root, link);
  const receipts = review.status.events.filter(event => event.draft_id === activeId && ['sent', 'not_sent'].includes(event.action));
  for (const receipt of receipts) {
    root.append(element('p', `${receipt.action === 'sent' ? 'Confirmed sent' : 'Confirmed unsent'}: ${receipt.detail}`, 'subtle'));
  }
  noteEdit = element('textarea');
  noteEdit.rows = 2;
  noteEdit.maxLength = 3000;
  noteOriginal = draft.note;
  noteEdit.value = noteOriginal;
  const actions = element('div', '', 'actions');
  actions.append(button('Save note', () => act('note', {note: noteEdit.value}, 'Note saved for the AI.')),
    button('Undo note changes', () => { noteEdit.value = noteOriginal; }));
  root.append(field('Note for the AI', noteEdit), actions);
}

/** @returns {Promise<void>} */
async function closeReview() {
  if (busy || noteDirty()) {
    tell('Wait for the current action and save or undo your note before closing.', true);
    return;
  }
  busy = true;
  const control = byId('done');
  control.disabled = true;
  try {
    await request('done', {});
    byId('workspace').hidden = true;
    byId('review-nav').hidden = true;
    tell('Review finished. Your notes, approvals, and outcomes are saved. You can close this tab.');
    window.close();
  } catch (error) {
    control.disabled = false;
    tell(error.message, true);
  } finally {
    busy = false;
  }
}

/** @returns {Promise<void>} */
async function start() {
  try {
    review = await request('state');
    renderResearch(review.comparison);
    const picker = byId('drafts');
    for (const {payload} of review.status.drafts) {
      const option = element('option', `${payload.provider} (${human(payload.channel)})`);
      option.value = payload.id;
      picker.append(option);
    }
    activeId = picker.value;
    picker.addEventListener('change', () => {
      if (busy || noteDirty()) {
        picker.value = activeId;
        tell('Finish the current action or save your note before switching requests.', true);
        return;
      }
      activeId = picker.value;
      renderDraft();
    });
    renderDraft();
    byId('draft-picker').hidden = !activeId;
    byId('chat-status').textContent = review.chat_listening ? 'Your AI session is listening for Done & close.' : 'Notes will be saved for your AI to read next time.';
    byId('workspace').hidden = false;
    byId('review-nav').hidden = false;
    byId('done').disabled = false;
    byId('done').addEventListener('click', closeReview);
    byId('cancel').addEventListener('click', () => { if (!busy) byId('editor').close(); });
    tell(review.demo ? 'Synthetic demo. External outreach is disabled.' : 'Nothing is sent from this review window.');
  } catch (error) {
    tell(`Review unavailable: ${error.message}`, true);
  }
}

start();
