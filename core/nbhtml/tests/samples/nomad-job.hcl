# Nomad job: two instances of the web service behind Consul.
job "web" {
  datacenters = ["eu-west-1"]
  type        = "service"

  update {
    max_parallel     = 1
    min_healthy_time = "30s"
    auto_revert      = true
  }

  group "app" {
    count = 2

    network {
      port "http" { to = 8080 }
    }

    service {
      name = "web"
      port = "http"
      tags = ["traefik.enable=true", "version-${NOMAD_META_version}"]

      check {
        type     = "http"
        path     = "/healthz"
        interval = "10s"
        timeout  = "2s"
      }
    }

    task "server" {
      driver = "docker"

      config {
        image = "registry.example.com/web:1.8.2"
        ports = ["http"]
      }

      env {
        LOG_LEVEL = "info"
        WORKERS   = 4
      }

      resources {
        cpu    = 500 # MHz
        memory = 256 # MB
      }
    }
  }
}

      template {
        data = <<EOH
UPSTREAM="${NOMAD_UPSTREAM_ADDR_api}"
EOH
        destination = "local/app.env"
      }
