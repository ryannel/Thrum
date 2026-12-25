// The operator's HTTPS edge for a single match service.
package main

import (
	"flag"
	"fmt"
	"log"
	"net"
	"net/http"
	"net/http/httputil"
	"net/netip"
	"net/url"
	"strings"
	"sync"
	"time"
)

const clientHeader = "X-Thrum-Client-IP"

type settings struct {
	listen, upstream, cert, key, origins string
	perClient                            int
}

type edge struct {
	reverse    *httputil.ReverseProxy
	admissions slots
	origins    map[string]bool
}

func (cfg settings) server() (*http.Server, error) {
	upstream, err := url.Parse(cfg.upstream)
	if err != nil || upstream.Scheme != "http" || upstream.Hostname() == "" ||
		upstream.User != nil || upstream.Path != "" || upstream.RawQuery != "" ||
		upstream.ForceQuery || upstream.Fragment != "" {
		return nil, fmt.Errorf("upstream must be an HTTP origin (http://host:port)")
	}
	if cfg.perClient < 1 {
		return nil, fmt.Errorf("per-client must be positive")
	}
	origins := make(map[string]bool)
	for _, origin := range strings.Split(cfg.origins, ",") {
		if origin = strings.TrimSpace(origin); origin != "" {
			origins[origin] = true
		}
	}

	transport := &http.Transport{
		// One connection per request, as required by the match service.
		DisableKeepAlives:     true,
		DisableCompression:    true,
		DialContext:           (&net.Dialer{Timeout: 3 * time.Second}).DialContext,
		ResponseHeaderTimeout: 10 * time.Second,
		ExpectContinueTimeout: time.Second,
	}
	proxy := &httputil.ReverseProxy{
		Transport: transport,
		Rewrite: func(req *httputil.ProxyRequest) {
			req.SetURL(upstream)
			peer, _ := netip.ParseAddrPort(req.In.RemoteAddr) // validated before forwarding
			req.Out.Header.Set(clientHeader, peer.Addr().Unmap().String())
			req.Out.Header.Del("Upgrade")
			req.Out.Header.Del("Connection")
		},
	}
	handler := &edge{proxy, slots{limit: cfg.perClient, pending: make(map[netip.Addr]int)}, origins}
	protocols := new(http.Protocols)
	protocols.SetHTTP1(true)
	return &http.Server{
		Addr:              cfg.listen,
		Protocols:         protocols,
		ReadHeaderTimeout: 3 * time.Second,
		ReadTimeout:       10 * time.Second,
		WriteTimeout:      20 * time.Second,
		IdleTimeout:       15 * time.Second,
		MaxHeaderBytes:    16 << 10,
		Handler:           handler,
	}, nil
}

func (e *edge) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	peer, err := netip.ParseAddrPort(r.RemoteAddr)
	if err != nil {
		http.Error(w, "invalid peer address", http.StatusBadRequest)
		return
	}
	client := network(peer.Addr().Unmap())
	// A full upstream can reply before it reads any of the request body.
	if err := http.NewResponseController(w).EnableFullDuplex(); err != nil {
		http.Error(w, "cannot stream request", http.StatusInternalServerError)
		return
	}
	if !e.admissions.reserve(client) {
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		w.Header().Set("Vary", "Origin")
		w.Header().Set("Connection", "close")
		if origins := r.Header.Values("Origin"); len(origins) > 0 && e.origins[origins[len(origins)-1]] {
			w.Header().Set("Access-Control-Allow-Origin", origins[len(origins)-1])
		}
		w.WriteHeader(http.StatusServiceUnavailable)
		fmt.Fprint(w, `{"reason":"busy"}`)
		return
	}
	defer e.admissions.release(client)
	e.reverse.ServeHTTP(w, r)
}

// network is whom a limit counts, as in the match service: an IPv4 address, or the /64 a home or a phone is given.
func network(address netip.Addr) netip.Addr {
	if address.Is4() {
		return address
	}
	prefix, _ := address.WithZone("").Prefix(64) // every IPv6 address has one
	return prefix.Addr()
}

type slots struct {
	mu      sync.Mutex
	limit   int
	pending map[netip.Addr]int
}

func (s *slots) reserve(client netip.Addr) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.pending[client] >= s.limit {
		return false
	}
	s.pending[client]++
	return true
}

func (s *slots) release(client netip.Addr) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.pending[client] == 1 {
		delete(s.pending, client)
	} else {
		s.pending[client]--
	}
}

func main() {
	var cfg settings
	flag.StringVar(&cfg.listen, "listen", "127.0.0.1:8443", "HTTPS listen address")
	flag.StringVar(&cfg.upstream, "upstream", "http://127.0.0.1:8080", "match service HTTP origin")
	flag.StringVar(&cfg.cert, "cert", "", "TLS certificate or chain (PEM)")
	flag.StringVar(&cfg.key, "key", "", "TLS private key (PEM)")
	flag.StringVar(&cfg.origins, "origins", "", "comma-separated game origins (same as THRUM_MATCH_ORIGINS)")
	flag.IntVar(&cfg.perClient, "per-client", 8, "unfinished requests per IPv4 address or IPv6 /64 network (same as THRUM_MATCH_UNFINISHED_PER_IP)")
	flag.Parse()
	server, err := cfg.server()
	if err != nil {
		log.Fatal(err)
	}
	if cfg.cert == "" || cfg.key == "" {
		log.Fatal("both -cert and -key are required")
	}
	log.Fatal(server.ListenAndServeTLS(cfg.cert, cfg.key))
}
