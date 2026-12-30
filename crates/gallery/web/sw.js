// hands clicks on notifications to the page (crates/winui/src/app_notification.rs);
// it caches nothing
self.addEventListener('notificationclick', event => {
  event.notification.close();
  event.waitUntil((async () => {
    const pages = await clients.matchAll({ type: 'window', includeUncontrolled: true });
    if (!pages.length) return clients.openWindow('./#AppNotification');
    for (const page of pages) page.postMessage({ appNotification: event.notification.tag, action: event.action });
    await (pages.find(page => page.focused) ?? pages[0]).focus();
  })());
});
