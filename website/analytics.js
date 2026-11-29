/*
 * Google Analytics 4 is intentionally opt-in. Set the measurement ID below
 * when the project is ready to collect analytics; leave it empty to send no
 * requests and set no cookies.
 */
window.MESHCTL_MCP_GA4_ID = '';

(function () {
  const id = window.MESHCTL_MCP_GA4_ID;
  if (!id || !/^G-[A-Z0-9-]+$/i.test(id)) return;

  window.dataLayer = window.dataLayer || [];
  window.gtag = function () { window.dataLayer.push(arguments); };
  window.gtag('js', new Date());
  window.gtag('config', id, { anonymize_ip: true });

  const script = document.createElement('script');
  script.async = true;
  script.src = 'https://www.googletagmanager.com/gtag/js?id=' + encodeURIComponent(id);
  document.head.appendChild(script);

  document.addEventListener('click', function (event) {
    const link = event.target.closest('a');
    if (!link || !window.gtag) return;
    const href = link.href || '';
    if (href.startsWith('https://github.com/')) {
      window.gtag('event', 'github_click', { link_url: href, link_text: link.textContent.trim() });
    }
    if (href.includes('mesh-agent-mcp')) {
      window.gtag('event', 'install_or_docs_click', { link_url: href, link_text: link.textContent.trim() });
    }
  });
})();
