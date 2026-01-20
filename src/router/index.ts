import { createRouter, createWebHistory } from 'vue-router'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    {
      path: '/',
      name: 'home',
      component: () => import('../views/HomePage.vue')
    },
    {
      path: '/instances',
      name: 'instances',
      component: () => import('../views/InstancesPage.vue')
    },
    {
      path: '/instances/:id',
      name: 'instance-detail',
      component: () => import('../views/InstanceDetailPage.vue')
    },
    {
      path: '/server',
      name: 'server',
      component: () => import('../views/ServerPage.vue')
    }
  ]
})

export default router
