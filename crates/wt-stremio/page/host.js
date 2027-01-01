// What the panel says about each person, and what the host can do there: not wait for somebody, and pass the role on.
// For the role see docs/FAST.md, section 8. The relay decides, this only shows what the program says. Without `hostName` the relay does
// not know of it. Runs right after inject.js, which hands over what it needs in `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  const { T, send, make, button } = P;

  const pass = to => send('pass-host', { to });
  const small = b => { b.classList.add('wt-small'); return b; };

  // Who the host is, and to whom they can pass that.
  const role = (row, name, s) => {
    if (!s.hostName) return;
    if (name === s.hostName) row.append(make('small', 'wt-is-host', T("L'hôte")));
    if (!s.host) return;
    if (s.asked) { if (name === s.asked) row.append(small(button('x', T('Annuler'), '', () => pass('')))); }
    else if (s.canHost.includes(name)) row.append(small(button('crown', T('Rendre hôte'), '', () => pass(name))));
  };

  // Who holds the room up, or may load without holding it up, on a line of its own under the name.
  const waitLine = (row, name, s) => {
    const skipped = (s.notWaited || []).includes(name);
    if (!skipped && !(s.loading || []).includes(name)) return;
    const line = make('div', 'wt-wait');
    // Texts of the original for a list, with blanks and a picture in front.
    line.append(make('span', 'wt-hint', T(skipped ? "   ⏩ on ne l'attend pas" : '   ⏳ chargement…').replace(/^[^\p{L}]+/u, '')));
    if (s.host && name !== s.name)
      line.append(small(button('users', T(skipped ? "L'attendre" : "Ne plus l'attendre"), '', () => send('wait-for', { who: name, on: skipped }))));
    row.append(line);
  };

  let card = null, shown = '';

  W.host = {
    // One person in the panel's list. `names` has them as they are; what the list shows may be cut.
    row(row, at, s) {
      const name = (s.names || [])[at];
      role(row, name, s);
      if (name) waitLine(row, name, s);
    },

    // What is to be said under that list.
    people(list, s) {
      if (!s.hostName || !s.host) return;
      if (s.asked) list.append(make('div', 'wt-hint', T(s.yes ? "{0} a dit oui : le changement se fait dès que plus rien d'autre n'est en cours." : 'En attente de la réponse de {0}…', s.asked)));
      else if (s.names.some(name => name !== s.hostName && !s.canHost.includes(name)))
        list.append(make('div', 'wt-hint', T("Pour devenir l'hôte, il faut avoir stremiowt-rs, et un nom que personne d'autre n'a ici.")));
    },

    // For whoever is asked, also with the panel closed and a film on. It goes away when the question does.
    card(s) {
      const what = s.asksMe ? JSON.stringify([s.hostName, s.yes]) : '';
      if (what === shown && (!card || document.body.contains(card))) return;
      if (card) card.remove();
      card = null;
      shown = what;
      if (!what) return;
      card = make('div');
      card.id = 'wt-host';
      card.append(make('p', null, s.yes ? T("Tu deviens l'hôte dès que plus rien d'autre n'est en cours.") : T("{0} te propose de devenir l'hôte.", s.hostName)));
      const answer = (text, yes, kind) => {
        const b = make('button', 'wt-btn' + kind, text);
        b.onclick = e => { e.stopPropagation(); send('answer-host', { yes }); };
        card.append(b);
      };
      if (!s.yes) answer(T('Accepter'), true, ' primary');
      answer(s.yes ? T('Annuler') : T('Refuser'), false, '');
      document.body.appendChild(card);
    },
  };
})();
